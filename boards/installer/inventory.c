// Read-only preflight. Never link the installer or its disk records here.
#include <efi.h>

static EFI_SIMPLE_TEXT_OUT_PROTOCOL *out;

static void print(CHAR16 *text)
{
    out->OutputString(out, text);
}

static void decimal(UINT64 value)
{
    CHAR16 digits[21];
    UINTN i = 20;
    digits[i] = 0;
    do {
        digits[--i] = '0' + value % 10;
        value /= 10;
    } while (value);
    print(&digits[i]);
}

static CHAR16 *transport(EFI_BOOT_SERVICES *bs, EFI_HANDLE h)
{
    EFI_DEVICE_PATH_PROTOCOL *p;
    EFI_GUID path = EFI_DEVICE_PATH_PROTOCOL_GUID;
    if (bs->HandleProtocol(h, &path, (VOID **)&p)) return L"unknown";
    for (UINTN n = 0; n < 64 && !IsDevicePathEndType(p); n++) {
        if (DevicePathNodeLength(p) < sizeof(*p)) break;
        if (DevicePathType(p) == MESSAGING_DEVICE_PATH) {
            if (p->SubType == MSG_USB_DP) return L"USB";
            if (p->SubType == MSG_SATA_DP) return L"SATA";
            if (p->SubType == 0x17) return L"NVMe";
        }
        p = NextDevicePathNode(p);
    }
    return L"other";
}

static void inventory(EFI_BOOT_SERVICES *bs, EFI_HANDLE image)
{
    EFI_GUID bio = EFI_BLOCK_IO_PROTOCOL_GUID;
    EFI_GUID loaded = EFI_LOADED_IMAGE_PROTOCOL_GUID;
    EFI_LOADED_IMAGE_PROTOCOL *self;
    EFI_HANDLE *handles;
    UINTN count;
    if (bs->HandleProtocol(image, &loaded, (VOID **)&self) ||
        bs->LocateHandleBuffer(ByProtocol, &bio, NULL, &count, &handles)) {
        print(L"Inventory unavailable\r\n");
        return;
    }
    for (UINTN i = 0; i < count; i++) {
        EFI_BLOCK_IO_PROTOCOL *io;
        if (bs->HandleProtocol(handles[i], &bio, (VOID **)&io) || !io->Media) {
            print(L"Unreadable handle\r\n");
            continue;
        }
        EFI_BLOCK_IO_MEDIA *m = io->Media;
        if (!m->MediaPresent || m->LogicalPartition) continue;
        print(transport(bs, handles[i]));
        print(L" bytes=");
        if (!m->BlockSize || m->LastBlock >= (~(UINT64)0) / m->BlockSize)
            print(L"invalid");
        else
            decimal((m->LastBlock + 1) * m->BlockSize);
        print(L" block=");
        decimal(m->BlockSize);
        if (self->DeviceHandle == handles[i]) print(L" boot");
        if (m->ReadOnly) print(L" read-only");
        print(L"\r\n");
    }
    print(L"AOS inventory complete\r\n");
}

EFI_STATUS EFIAPI efi_main(EFI_HANDLE image, EFI_SYSTEM_TABLE *st)
{
    out = st->ConOut;
    out->EnableCursor(out, FALSE);
    out->ClearScreen(out);
    print(L"agentOS firmware disk inventory (no writes)\r\n");
    inventory(st->BootServices, image);
    print(L"Record sizes only. This system will power off in 20 seconds.\r\n");
    for (unsigned i = 0; i < 20; i++)
        st->BootServices->Stall(1000000);
    st->RuntimeServices->ResetSystem(EfiResetShutdown, EFI_SUCCESS, 0, NULL);
    return EFI_ABORTED;
}
