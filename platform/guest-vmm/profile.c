#include <platform/guest_profile.h>

static bool add_fits(uint64_t base, uint64_t length, uint64_t limit)
{
    return length <= limit && base <= limit - length;
}

static bool hash_present(const uint8_t hash[32])
{
    uint8_t aggregate = 0u;
    for (size_t i = 0u; i < 32u; i++) aggregate |= hash[i];
    return aggregate != 0u;
}

static bool region_overlaps(uint64_t a, uint64_t a_length,
                            uint64_t b, uint64_t b_length)
{
    if (a_length == 0u || b_length == 0u) return false;
    if (!add_fits(a, a_length, UINT64_MAX) ||
        !add_fits(b, b_length, UINT64_MAX)) return true;
    return a < b + b_length && b < a + a_length;
}

static bool bytes_are_zero(const void *buffer, size_t length)
{
    const uint8_t *bytes = (const uint8_t *)buffer;
    uint8_t aggregate = 0u;
    for (size_t i = 0u; i < length; i++) aggregate |= bytes[i];
    return aggregate == 0u;
}

static bool cpu_features_valid(const aos_guest_cpu_features_t *features)
{
    if (features->version == 0u) {
        return features->reserved == 0u && features->required == 0u &&
               features->prohibited == 0u;
    }
    return features->version == AOS_GUEST_CPU_FEATURES_VERSION &&
           features->reserved == 0u &&
           (features->required & ~AOS_GUEST_CPU_FEATURE_ALL) == 0u &&
           (features->prohibited & ~AOS_GUEST_CPU_FEATURE_ALL) == 0u &&
           (features->required & features->prohibited) == 0u;
}

static bool media_path_is_normalized(const char *path, uint16_t length)
{
    if (length == 0u || path[0] == '/' || path[length - 1u] == '/') {
        return false;
    }
    uint16_t component_start = 0u;
    for (uint16_t i = 0u; i <= length; i++) {
        uint8_t byte = (uint8_t)path[i];
        if (i < length && (byte == 0u || byte > 0x7fu)) return false;
        if (i == length || byte == '/') {
            uint16_t component_length = i - component_start;
            if (component_length == 0u ||
                (component_length == 1u && path[component_start] == '.') ||
                (component_length == 2u && path[component_start] == '.' &&
                 path[component_start + 1u] == '.')) {
                return false;
            }
            component_start = i + 1u;
        }
    }
    return true;
}

bool aos_guest_profile_region_contains(const aos_guest_profile_manifest_t *profile,
                                       uint64_t address, uint64_t length)
{
    if (profile == NULL || address < profile->guest_gpa_base) return false;
    uint64_t offset = address - profile->guest_gpa_base;
    return add_fits(offset, length, profile->ram_size);
}

enum aos_guest_profile_error
aos_guest_profile_validate(const aos_guest_profile_manifest_t *profile)
{
    if (profile == NULL) return AOS_GUEST_PROFILE_ERR_NULL;
    if (profile->magic != AOS_GUEST_PROFILE_MAGIC ||
        profile->schema_version != AOS_GUEST_PROFILE_VERSION ||
        profile->manifest_size != AOS_GUEST_PROFILE_SIZE) {
        return AOS_GUEST_PROFILE_ERR_HEADER;
    }
    if (profile->architecture < AOS_GUEST_ARCH_AARCH64 ||
        profile->architecture > AOS_GUEST_ARCH_RISCV64 ||
        profile->boot_protocol < AOS_GUEST_BOOT_FDT_DIRECT ||
        profile->boot_protocol > AOS_GUEST_BOOT_PROCESS ||
        profile->kernel_format < AOS_GUEST_KERNEL_LINUX_IMAGE ||
        profile->kernel_format > AOS_GUEST_KERNEL_UEFI ||
        profile->control_type == 0u) {
        return AOS_GUEST_PROFILE_ERR_ENUM;
    }
    if ((profile->flags & ~(AOS_GUEST_PROFILE_AUTOSTART |
                            AOS_GUEST_PROFILE_HAS_INITRD |
                            AOS_GUEST_PROFILE_ENTRY_FROM_IMAGE |
                            AOS_GUEST_PROFILE_HASHED_ARTIFACTS |
                            AOS_GUEST_PROFILE_INITRD_FROM_MEDIA)) != 0u) {
        return AOS_GUEST_PROFILE_ERR_FLAGS;
    }
    if (profile->profile_id_length == 0u ||
        profile->profile_id_length > AOS_GUEST_PROFILE_ID_MAX ||
        profile->profile_id[profile->profile_id_length] != '\0' ||
        profile->command_line_length > AOS_GUEST_PROFILE_CMDLINE_MAX ||
        profile->command_line[profile->command_line_length] != '\0' ||
        profile->media_initrd_path_length > AOS_GUEST_PROFILE_MEDIA_PATH_MAX ||
        profile->media_initrd_path[profile->media_initrd_path_length] != '\0') {
        return AOS_GUEST_PROFILE_ERR_TEXT;
    }
    if (!bytes_are_zero(&profile->profile_id[profile->profile_id_length + 1u],
                        sizeof(profile->profile_id) -
                            profile->profile_id_length - 1u) ||
        !bytes_are_zero(&profile->command_line[profile->command_line_length + 1u],
                        sizeof(profile->command_line) -
                            profile->command_line_length - 1u) ||
        !bytes_are_zero(&profile->media_initrd_path[
                            profile->media_initrd_path_length + 1u],
                        sizeof(profile->media_initrd_path) -
                            profile->media_initrd_path_length - 1u)) {
        return AOS_GUEST_PROFILE_ERR_TEXT;
    }
    if (!cpu_features_valid(&profile->cpu_features) ||
        (((profile->cpu_features.required | profile->cpu_features.prohibited) &
          AOS_GUEST_CPU_FEATURE_X86_V2) &&
         (profile->architecture != AOS_GUEST_ARCH_X86_64 ||
          profile->boot_protocol != AOS_GUEST_BOOT_UEFI || profile->vcpu_count != 1u))) {
        return AOS_GUEST_PROFILE_ERR_CPU;
    }
    if (profile->vcpu_count == 0u ||
        profile->vcpu_count > AOS_GUEST_PROFILE_VCPU_MAX ||
        profile->ram_size < AOS_GUEST_PROFILE_RAM_MIN ||
        profile->ram_size > AOS_GUEST_PROFILE_RAM_MAX ||
        (profile->ram_size & (AOS_GUEST_PROFILE_RAM_ALIGN - 1u)) != 0u ||
        (profile->guest_gpa_base & UINT64_C(0xfff)) != 0u ||
        (profile->vmm_hva_base & UINT64_C(0xfff)) != 0u ||
        !add_fits(profile->guest_gpa_base, profile->ram_size, UINT64_MAX) ||
        !add_fits(profile->vmm_hva_base, profile->ram_size, UINT64_MAX)) {
        return AOS_GUEST_PROFILE_ERR_MEMORY;
    }
    bool has_dtb = profile->dtb_max_bytes != 0u;
    if (!has_dtb &&
        (profile->boot_protocol != AOS_GUEST_BOOT_UEFI ||
         profile->dtb_load_address != 0u || hash_present(profile->dtb_sha256))) {
        return AOS_GUEST_PROFILE_ERR_ARTIFACT;
    }
    if (profile->kernel_max_bytes == 0u ||
        !aos_guest_profile_region_contains(profile,
                                           profile->kernel_load_address,
                                           profile->kernel_max_bytes) ||
        (has_dtb && !aos_guest_profile_region_contains(profile,
                                           profile->dtb_load_address,
                                           profile->dtb_max_bytes))) {
        return AOS_GUEST_PROFILE_ERR_ARTIFACT;
    }
    if (has_dtb && region_overlaps(profile->kernel_load_address,
                        profile->kernel_max_bytes,
                        profile->dtb_load_address,
                        profile->dtb_max_bytes)) {
        return AOS_GUEST_PROFILE_ERR_ARTIFACT;
    }
    if ((profile->flags & AOS_GUEST_PROFILE_HAS_INITRD) != 0u) {
        if (profile->initrd_max_bytes == 0u ||
            !aos_guest_profile_region_contains(profile,
                                               profile->initrd_load_address,
                                               profile->initrd_max_bytes)) {
            return AOS_GUEST_PROFILE_ERR_ARTIFACT;
        }
        if (region_overlaps(profile->kernel_load_address,
                            profile->kernel_max_bytes,
                            profile->initrd_load_address,
                            profile->initrd_max_bytes) ||
            (has_dtb && region_overlaps(profile->dtb_load_address,
                            profile->dtb_max_bytes,
                            profile->initrd_load_address,
                            profile->initrd_max_bytes))) {
            return AOS_GUEST_PROFILE_ERR_ARTIFACT;
        }
    } else if (profile->initrd_load_address != 0u ||
               profile->initrd_max_bytes != 0u ||
               hash_present(profile->initrd_sha256)) {
        return AOS_GUEST_PROFILE_ERR_ARTIFACT;
    }
    bool initrd_from_media =
        (profile->flags & AOS_GUEST_PROFILE_INITRD_FROM_MEDIA) != 0u;
    if (initrd_from_media != (profile->media_initrd_path_length != 0u) ||
        (initrd_from_media &&
         (((profile->flags & AOS_GUEST_PROFILE_HAS_INITRD) == 0u) ||
          ((profile->device_flags & AOS_GUEST_DEVICE_BLOCK) == 0u) ||
          !media_path_is_normalized(profile->media_initrd_path,
                                    profile->media_initrd_path_length)))) {
        return AOS_GUEST_PROFILE_ERR_ARTIFACT;
    }
    if ((profile->flags & AOS_GUEST_PROFILE_ENTRY_FROM_IMAGE) == 0u &&
        !aos_guest_profile_region_contains(profile,
                                           profile->kernel_entry_address, 1u)) {
        return AOS_GUEST_PROFILE_ERR_ARTIFACT;
    }
    if ((profile->kernel_format == AOS_GUEST_KERNEL_LINUX_IMAGE) !=
        ((profile->flags & AOS_GUEST_PROFILE_ENTRY_FROM_IMAGE) != 0u)) {
        return AOS_GUEST_PROFILE_ERR_ARTIFACT;
    }
    if ((profile->flags & AOS_GUEST_PROFILE_HASHED_ARTIFACTS) != 0u &&
        (!hash_present(profile->profile_sha256) ||
         !hash_present(profile->kernel_sha256) ||
         (has_dtb && !hash_present(profile->dtb_sha256)) ||
         (((profile->flags & AOS_GUEST_PROFILE_HAS_INITRD) != 0u) &&
          !hash_present(profile->initrd_sha256)))) {
        return AOS_GUEST_PROFILE_ERR_ARTIFACT;
    }
    if ((profile->device_flags & ~AOS_GUEST_DEVICE_ALL) != 0u ||
        ((profile->device_flags & AOS_GUEST_DEVICE_PCI) &&
         (profile->architecture != AOS_GUEST_ARCH_X86_64 ||
          profile->boot_protocol != AOS_GUEST_BOOT_UEFI || profile->vcpu_count != 1u ||
          profile->device_flags != (AOS_GUEST_DEVICE_PCI | AOS_GUEST_DEVICE_BLOCK |
                                    AOS_GUEST_DEVICE_NET | AOS_GUEST_DEVICE_CONSOLE))) ||
        (profile->device_flags & AOS_GUEST_DEVICE_CONSOLE) == 0u ||
        (((profile->device_flags & AOS_GUEST_DEVICE_BLOCK) == 0u) &&
         profile->block_media != UINT16_MAX) ||
        (((profile->device_flags & AOS_GUEST_DEVICE_NET) == 0u) &&
         profile->network_client != UINT16_MAX)) {
        return AOS_GUEST_PROFILE_ERR_DEVICE;
    }
    return AOS_GUEST_PROFILE_OK;
}

enum aos_guest_profile_error
aos_guest_profile_validate_selected(
    const aos_guest_profile_manifest_t *const profiles[], size_t count)
{
    if (profiles == NULL || count == 0u ||
        count > AOS_GUEST_PROFILE_SELECTED_MAX) {
        return AOS_GUEST_PROFILE_ERR_RESOURCE;
    }

    uint64_t total_ram = 0u;
    for (size_t i = 0u; i < count; i++) {
        enum aos_guest_profile_error result =
            aos_guest_profile_validate(profiles[i]);
        if (result != AOS_GUEST_PROFILE_OK) return result;
        if (profiles[i]->ram_size > AOS_GUEST_PROFILE_RAM_MAX - total_ram) {
            return AOS_GUEST_PROFILE_ERR_RESOURCE;
        }
        total_ram += profiles[i]->ram_size;

        for (size_t j = 0u; j < i; j++) {
            if (profiles[i]->guest_id == profiles[j]->guest_id ||
                region_overlaps(profiles[i]->guest_gpa_base,
                                profiles[i]->ram_size,
                                profiles[j]->guest_gpa_base,
                                profiles[j]->ram_size) ||
                region_overlaps(profiles[i]->vmm_hva_base,
                                profiles[i]->ram_size,
                                profiles[j]->vmm_hva_base,
                                profiles[j]->ram_size)) {
                return AOS_GUEST_PROFILE_ERR_RESOURCE;
            }
        }
    }
    return AOS_GUEST_PROFILE_OK;
}
