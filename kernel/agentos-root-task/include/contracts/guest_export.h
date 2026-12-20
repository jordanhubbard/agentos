/* Diagnostic ABI, single AArch64 guest, little endian. No CPtrs.
 * Only the trusted QEMU harness may read this private VMM page. */
#pragma once
#define EXPORT_VA 0x37500000UL
#define EXPORT_MAGIC 0x414f534558503031ULL
#define EXPORT_FRAMES 256u

typedef struct {
    uint64_t ready, last_idx, num, desc_gpa, avail_gpa, used_gpa;
} export_queue_t;
typedef struct {
    uint64_t id, status, irq, interrupt_status, generation, queue_sel;
    uint64_t device_sel, driver_sel, notify, features_ok, count;
    export_queue_t queues[2];
} export_device_t;
typedef struct {
    uint64_t magic, version, frames, gpa, user_words, sys_words, valid;
    uint64_t phys[EXPORT_FRAMES]; /* GPA order, 2 MiB pages */
    seL4_UserContext user;
    uint64_t sys[seL4_VCPUReg_Num];
    export_device_t devices[3]; /* block, net, console */
} guest_export_t;
_Static_assert(sizeof(guest_export_t) <= 4096, "export page overflow");
_Static_assert(sizeof(seL4_UserContext) == 36 * 8 && seL4_VCPUReg_Num == 24,
               "update the capture ABI for this kernel");

#ifdef AGENTOS_GUEST_EXPORT_TEST
struct virtio_device;
const struct virtio_device *export_block_idle(void);
const struct virtio_device *export_net(void);
const struct virtio_device *export_console(void);
#endif
