// Component test for post-flush record comparison. The QEMU suite separately
// drives firmware Block I/O and injects read errors via blkdebug.
#include <assert.h>
#include <stdio.h>
#include <string.h>

#define PC_SHA "test"
#define PI_SHA "test"
#define PC_SIZE 0
#define PI_SIZE 0
#include "../../boards/installer/install.c"

const UINT8 pc[] = {0}, pc_end[] = {0}, pi[] = {0}, pi_end[] = {0};
static UINT8 disk[PAGE + CHUNK + 512];
static UINT64 records[3 * RECORD / 8];
static unsigned reads;

static EFI_STATUS EFIAPI read_disk(EFI_BLOCK_IO_PROTOCOL *io, UINT32 id,
                                  EFI_LBA lba, UINTN len, VOID *dst)
{
    assert(io && id == 27 && reads < 2);
    assert(lba * 512 == PAGE + reads * CHUNK);
    assert(len == (reads ? 512 : CHUNK));
    memcpy(dst, disk + lba * 512, len);
    reads++;
    return EFI_SUCCESS;
}

static int check(Target t)
{
    reads = 0;
    return verify_body(t, sizeof records);
}

int main(void)
{
    UINT8 path[] = {
        ACPI_DEVICE_PATH, ACPI_DP, 12, 0, 0,0,0,0, 0,0,0,0,
        HARDWARE_DEVICE_PATH, HW_PCI_DP, 6, 0, 0, 0,
        MESSAGING_DEVICE_PATH, MSG_USB_DP, 6, 0, 1, 0,
        MESSAGING_DEVICE_PATH, MSG_DEVICE_LOGICAL_UNIT_DP, 5, 0, 0,
        END_DEVICE_PATH_TYPE, END_ENTIRE_DEVICE_PATH_SUBTYPE, 4, 0
    };
    EFI_DEVICE_PATH_PROTOCOL *p = (void *)path;
    assert(!target_path(NULL));
    assert(target_path(p));
    path[30] = END_INSTANCE_DEVICE_PATH_SUBTYPE;
    assert(!target_path(p));
    path[30] = END_ENTIRE_DEVICE_PATH_SUBTYPE;
    path[25] = MSG_SATA_DP;
    assert(!target_path(p));
    path[25] = MSG_DEVICE_LOGICAL_UNIT_DP;
    path[20] = 0;
    assert(!target_path(p));
    path[20] = 6;
    path[19] = MSG_SATA_DP;
    assert(!target_path(p));
    puts("PASS: USB path, malformed length, SATA, mixed transport and multiple instance refusal");
    EFI_BLOCK_IO_PROTOCOL io = {.ReadBlocks = read_disk};
    Target t = {.io = &io, .id = 27, .size = sizeof disk,
                .data = (const UINT8 *)records};
    records[RECORD / 8] = PAGE;
    records[2 * RECORD / 8] = PAGE + CHUNK;
    disk[PAGE] = 41;
    disk[sizeof disk - 1] = 67;
    memcpy((UINT8 *)records + RECORD + 8, disk + PAGE, PAGE);
    memcpy((UINT8 *)records + 2 * RECORD + 8, disk + PAGE + CHUNK, 512);
    assert(check(t) && reads == 2);
    const UINTN offsets[] = {PAGE, 2 * PAGE - 1, 2 * PAGE,
                             PAGE + CHUNK - 1, sizeof disk - 1};
    for (unsigned i = 0; i < sizeof offsets / sizeof offsets[0]; ++i) {
        disk[offsets[i]] ^= 1;
        assert(!check(t));
        disk[offsets[i]] ^= 1;
    }
    // The header still holds enrollment, outside the verified body.
    disk[PAGE - 1] ^= 1;
    assert(check(t) && reads == 2);
    puts("PASS: flushed records, implicit gaps, partial tail and header boundary");
    return 0;
}
