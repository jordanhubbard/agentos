// Offline UEFI diagnostic provisioner. No path argument or automatic
// selection of an unmarked disk. The signed-off host image is trusted.
#include "image.h"

static const UINT8 pc_tag[PAGE] = "agentOS blank v1 pc99 " PC_SHA;
#ifdef AOS_ARM_VIRT_ONLY
static const UINT8 pi_tag[PAGE] = "agentOS blank v1 arm-virt " PI_SHA;
#else
static const UINT8 pi_tag[PAGE] = "agentOS blank v1 pi5b " PI_SHA;
#endif
static UINT8 expected[PAGE] __attribute__((aligned(PAGE)));

static int write_record(Target t, UINTN off)
{
    const UINT8 *r = t.data + off;
    UINT64 pos = *(const UINT64 *)r;
    UINTN len = t.size - pos < PAGE ? t.size - pos : PAGE;
    for (UINTN i = 0; i < len; i++) expected[i] = r[8+i];
    return t.io->WriteBlocks(t.io, t.id, pos / 512, len, expected) == EFI_SUCCESS &&
           read_at(t, pos, len) && equal(expected, (const UINT8 *)buffer, len);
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
#ifdef AOS_ARM_VIRT_ONLY
        if (desktop) continue;
#endif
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
#ifdef AOS_ARM_VIRT_ONLY
    return L"AOS arm-virt readback passed - persistence unverified";
#else
    return t.tag == pc_tag ? L"AOS pc99 readback passed - persistence unverified"
                           : L"AOS pi5b readback passed - persistence unverified";
#endif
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
