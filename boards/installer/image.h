#pragma once
#include <efi.h>

#define PAGE 4096u
#define CHUNK (1024u * 1024u)
#define RECORD (PAGE + 8u)
extern const UINT8 pc[], pc_end[], pi[], pi_end[];
static UINT64 buffer[CHUNK / 8] __attribute__((aligned(PAGE)));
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
