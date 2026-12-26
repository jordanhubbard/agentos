// Standalone UEFI reader. No enrollment, write or flush operation.
#include "image.h"

_Static_assert(PC_SIZE != PI_SIZE, "verification requires distinct disk sizes");

static CHAR16 *verify(void)
{
    EFI_GUID guid = EFI_BLOCK_IO_PROTOCOL_GUID;
    EFI_GUID path_guid = EFI_DEVICE_PATH_PROTOCOL_GUID;
    EFI_BOOT_SERVICES *bs = sys->BootServices;
    EFI_HANDLE *handles;
    UINTN count;
    Target t = {0};
    if (bs->LocateHandleBuffer(ByProtocol, &guid, NULL, &count, &handles))
        return L"AOS enumeration failed";
    for (UINTN i = 0; i < count; i++) {
        EFI_BLOCK_IO_PROTOCOL *io;
        EFI_DEVICE_PATH_PROTOCOL *path = NULL;
        if (bs->HandleProtocol(handles[i], &guid, (VOID **)&io) || !io->Media)
            return L"AOS protocol failed";
        EFI_BLOCK_IO_MEDIA *m = io->Media;
        if (!m->MediaPresent || m->LogicalPartition || m->BlockSize != 512) continue;
        int desktop = m->LastBlock == PC_SIZE / 512 - 1;
        if (!desktop && m->LastBlock != PI_SIZE / 512 - 1) continue;
        if (bs->HandleProtocol(handles[i], &path_guid, (VOID **)&path) ||
            !target_path(path)) return L"AOS transport refused";
        if (t.io) return L"AOS ambiguous target";
        if (!io->ReadBlocks || m->IoAlign > PAGE || (m->IoAlign & (m->IoAlign - 1)))
            return L"AOS reader refused";
        t = (Target){.io = io, .id = m->MediaId, .size = desktop ? PC_SIZE : PI_SIZE,
                     .data = desktop ? pc : pi, .end = desktop ? pc_end : pi_end};
    }
    if (!t.io) return L"AOS no matching disk";
    UINTN length = (UINTN)t.end - (UINTN)t.data;
    if (!length || length % RECORD || *(const UINT64 *)t.data)
        return L"AOS invalid reference";
    if (!read_at(t, 0, PAGE) || !equal(t.data + 8, (const UINT8 *)buffer, PAGE))
        return L"AOS header check failed";
    if (!verify_body(t, length)) return L"AOS body check failed";
    if (!read_at(t, 0, PAGE) || !equal(t.data + 8, (const UINT8 *)buffer, PAGE))
        return L"AOS header changed";
    return t.size == PC_SIZE ? L"AOS pc99 disk matches" : L"AOS pi5b disk matches";
}

EFI_STATUS EFIAPI efi_main(EFI_HANDLE image, EFI_SYSTEM_TABLE *st)
{
    (void)image;
    sys = st;
    CHAR16 *result = verify();
    st->ConOut->EnableCursor(st->ConOut, FALSE);
    st->ConOut->ClearScreen(st->ConOut);
    st->ConOut->OutputString(st->ConOut, L"agentOS read-only disk check\r\n");
    st->ConOut->OutputString(st->ConOut, result);
    st->ConOut->OutputString(st->ConOut, L"\r\nPower off in 12 seconds.\r\n");
    for (unsigned i = 0; i < 12; i++)
        st->BootServices->Stall(1000000);
    st->RuntimeServices->ResetSystem(EfiResetShutdown, EFI_SUCCESS, 0, NULL);
    return EFI_ABORTED;
}
