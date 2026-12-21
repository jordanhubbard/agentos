// Offline UEFI diagnostic provisioner. No path argument or automatic
// selection of an unmarked disk. The signed-off host image is trusted.
#include <efi.h>

#define PAGE 4096u
#define CHUNK (1024u * 1024u)
#define RECORD (PAGE + 8u)
extern const UINT8 pc[], pc_end[], pi[], pi_end[];
static const UINT8 pc_tag[PAGE] = "agentOS blank v1 pc99 " PC_SHA;
static const UINT8 pi_tag[PAGE] = "agentOS blank v1 pi5b " PI_SHA;
static UINT64 buffer[CHUNK / 8] __attribute__((aligned(PAGE)));
static UINT8 expected[PAGE] __attribute__((aligned(PAGE)));
static EFI_SYSTEM_TABLE *sys;

// Accept only the device path forms exercised by the lab firmware.
// The firmware supplies the node buffers and remains trusted. A USB
// path alone cannot distinguish an external disk from an internal USB
// device, so all enrollment and blank-media checks still apply.
static int target_path(const EFI_DEVICE_PATH_PROTOCOL *path)
{
    int pci = 0, usb = 0, lun = 0;
    for (UINTN n = 0; path && n < 64; ++n) {
        UINTN len = DevicePathNodeLength(path);
        if (path->Type == END_DEVICE_PATH_TYPE) {
            if (len != END_DEVICE_PATH_LENGTH ||
                path->SubType != END_ENTIRE_DEVICE_PATH_SUBTYPE) return 0;
#ifdef AOS_PRIVATE_PCI_FAULT_TEST
            // Only in the temporary PCI fault-injection fixture.
            return pci && !usb;
#else
            return usb;
#endif
        }
        if (!n && path->Type == ACPI_DEVICE_PATH &&
            path->SubType == ACPI_DP && len == sizeof(ACPI_HID_DEVICE_PATH)) {
            // Root bridge.
        } else if (!usb && path->Type == HARDWARE_DEVICE_PATH &&
                   path->SubType == HW_PCI_DP && len == sizeof(PCI_DEVICE_PATH)) {
            pci = 1;
        } else if (pci && !lun && path->Type == MESSAGING_DEVICE_PATH &&
                   path->SubType == MSG_USB_DP && len == sizeof(USB_DEVICE_PATH)) {
            usb = 1;
        } else if (usb && !lun && path->Type == MESSAGING_DEVICE_PATH &&
                   path->SubType == MSG_DEVICE_LOGICAL_UNIT_DP && len == 5) {
            lun = 1;
        } else {
            return 0;
        }
        path = NextDevicePathNode(path);
    }
    return 0;
}

typedef struct {
    EFI_BLOCK_IO_PROTOCOL *io;
    UINT32 id;
    const UINT8 *tag, *data, *end;
    UINT64 size;
} Target;

static int equal(const UINT8 *a, const UINT8 *b, UINTN length)
{
    for (UINTN i = 0; i < length; i++)
        if (a[i] != b[i]) return 0;
    return 1;
}

static int read_at(Target t, UINT64 pos, UINTN len)
{
    return t.io->ReadBlocks(t.io, t.id, pos / 512, len, buffer) == EFI_SUCCESS;
}

static int write_record(Target t, UINTN off)
{
    const UINT8 *r = t.data + off;
    UINT64 pos = *(const UINT64 *)r;
    UINTN len = t.size - pos < PAGE ? t.size - pos : PAGE;
    for (UINTN i = 0; i < len; i++) expected[i] = r[8+i];
    return t.io->WriteBlocks(t.io, t.id, pos / 512, len, expected) == EFI_SUCCESS &&
           read_at(t, pos, len) && equal(expected, (const UINT8 *)buffer, len);
}

// Check the flushed image, including gaps that were never written. A later
// record may have damaged a page whose immediate readback already passed.
// Records are sorted, page-aligned and validated before any writes.
static int verify_body(Target t, UINTN length)
{
    UINTN off = RECORD;
    for (UINT64 pos = PAGE; pos < t.size;) {
        UINTN len = t.size - pos < CHUNK ? t.size - pos : CHUNK;
        if (!read_at(t, pos, len)) return 0;
        for (UINTN i = 0; i < len; i += PAGE) {
            UINTN n = len - i < PAGE ? len - i : PAGE;
            const UINT64 *actual = buffer + i / 8;
            if (off < length && *(const UINT64 *)(t.data + off) == pos + i) {
                if (!equal(t.data + off + 8, (const UINT8 *)actual, n)) return 0;
                off += RECORD;
            } else {
                for (UINTN j = 0; j < n / 8; j++)
                    if (actual[j]) return 0;
            }
        }
        pos += len;
    }
    return off == length;
}

static CHAR16 *install(void)
{
    EFI_GUID guid = EFI_BLOCK_IO_PROTOCOL_GUID;
    EFI_HANDLE *handles;
    EFI_BOOT_SERVICES *bs = sys->BootServices;
    UINTN count;
    Target t = {0};
    if (bs->LocateHandleBuffer(ByProtocol, &guid, NULL, &count, &handles))
        return L"AOS enumeration failed";
    for (UINTN i = 0; i < count; i++) {
        EFI_BLOCK_IO_PROTOCOL *io;
        if (bs->HandleProtocol(handles[i], &guid, (VOID **)&io) || !io->Media)
            return L"AOS protocol failed";
        EFI_BLOCK_IO_MEDIA *m = io->Media;
        if (!m->MediaPresent || m->LogicalPartition || m->BlockSize != 512 ||
            m->LastBlock < 7) continue;
        if (!io->ReadBlocks) return L"AOS no reader";
        if (m->IoAlign > PAGE || (m->IoAlign & (m->IoAlign - 1)))
            return L"AOS alignment refused";
        Target candidate = {.io = io, .id = m->MediaId};
        if (!read_at(candidate, 0, PAGE)) return L"AOS probe failed";
        int desktop = equal(pc_tag, (const UINT8 *)buffer, PAGE);
        if (!desktop && !equal(pi_tag, (const UINT8 *)buffer, PAGE)) continue;
        EFI_GUID path_guid = EFI_DEVICE_PATH_PROTOCOL_GUID;
        EFI_DEVICE_PATH_PROTOCOL *path = NULL;
        if (bs->HandleProtocol(handles[i], &path_guid, (VOID **)&path) ||
            !target_path(path)) return L"AOS transport refused";
        if (t.io) return L"AOS ambiguous target";
        t = candidate;
        t.size = desktop ? PC_SIZE : PI_SIZE;
        if (m->ReadOnly) return L"AOS read-only target";
        if (!io->WriteBlocks || !io->FlushBlocks) return L"AOS incomplete writer";
        if (m->LastBlock != t.size / 512 - 1)
            return L"AOS geometry refused";
        t.tag = desktop ? pc_tag : pi_tag;
        t.data = desktop ? pc : pi;
        t.end = desktop ? pc_end : pi_end;
    }
    if (!t.io) return L"AOS no enrollment";

    UINTN length = (UINTN)t.end - (UINTN)t.data;
    if (!length || length % RECORD) return L"AOS invalid payload";
    UINT64 previous = 0;
    for (UINTN off = 0; off < length; off += RECORD) {
        UINT64 pos = *(const UINT64 *)(t.data + off);
        if (pos % PAGE || pos >= t.size || (off ? pos <= previous : pos != 0))
            return L"AOS invalid extent";
        previous = pos;
    }
    sys->ConOut->OutputString(sys->ConOut, L"AOS scanning enrolled disk\r\n");
    for (UINT64 pos = PAGE; pos < t.size;) {
        UINTN len = t.size - pos < CHUNK ? t.size - pos : CHUNK;
        if (!read_at(t, pos, len)) return L"AOS scan failed";
        for (UINTN i = 0; i < len / 8; i++)
            if (buffer[i]) return L"AOS nonempty target";
        pos += len;
    }
    if (!read_at(t, 0, PAGE) || !equal(t.tag, (const UINT8 *)buffer, PAGE))
        return L"AOS enrollment changed";
    sys->ConOut->OutputString(sys->ConOut, L"AOS writing body\r\n");
    for (UINTN off = RECORD; off < length; off += RECORD)
        if (!write_record(t, off)) return L"AOS body failed";
    if (t.io->FlushBlocks(t.io)) return L"AOS flush failed";
    if (!verify_body(t, length)) return L"AOS body verification failed";
    sys->ConOut->OutputString(sys->ConOut, L"AOS flushed body verified\r\n");
    if (!read_at(t, 0, PAGE) || !equal(t.tag, (const UINT8 *)buffer, PAGE))
        return L"AOS enrollment changed";
    if (!write_record(t, 0)) return L"AOS header failed";
    if (t.io->FlushBlocks(t.io)) return L"AOS header flush failed - disk uncertain";
    // EFI success alone cannot establish stable storage on every transport.
    if (!read_at(t, 0, PAGE) || !equal(t.data + 8, (const UINT8 *)buffer, PAGE))
        return L"AOS final header mismatch - disk uncertain";
    return t.tag == pc_tag ? L"AOS pc99 readback passed - persistence unverified"
                           : L"AOS pi5b readback passed - persistence unverified";
}

EFI_STATUS EFIAPI efi_main(EFI_HANDLE image, EFI_SYSTEM_TABLE *st)
{
    (void)image;
    sys = st;
    CHAR16 *result = install();
    st->ConOut->EnableCursor(st->ConOut, FALSE);
    st->ConOut->ClearScreen(st->ConOut);
    st->ConOut->OutputString(st->ConOut, L"agentOS diagnostic writer\r\n");
    st->ConOut->OutputString(st->ConOut, result);
    st->ConOut->OutputString(st->ConOut, L"\r\nPower off in 12 seconds.\r\n");
    for (unsigned i = 0; i < 12; i++)
        st->BootServices->Stall(1000000);
    st->RuntimeServices->ResetSystem(EfiResetShutdown, EFI_SUCCESS, 0, NULL);
    return EFI_ABORTED;
}
