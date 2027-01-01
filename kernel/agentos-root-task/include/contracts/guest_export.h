/* Diagnostic ABI, single AArch64 guest, little endian. No CPtrs.
 * Only the trusted QEMU harness may read this private VMM page. */
#pragma once
#define EXPORT_VA 0x37500000UL
#define EXPORT_MAGIC 0x414f534558503031ULL
#ifdef AGENTOS_GUEST_FP_TEST
#ifdef AGENTOS_GUEST_EL0_TEST
#define EXPORT_VERSION 7u
#else
#define EXPORT_VERSION 6u
#endif
/* Suspend acknowledged but PC, IRQ state or an asserted v7 source
 * virtual timer prevents capture. Resume before another attempt. */
#define EXPORT_RETRY 11u
#else
#define EXPORT_VERSION 5u
#endif
#define EXPORT_DIST_VA (EXPORT_VA + 4096UL)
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
    uint64_t counter_hz, virtual_ticks;
    uint64_t receiver_counter, receiver_offset, receiver_cval;
    uint8_t expected_instance[16]; /* receiver only, hexadecimal lab ID */
    uint64_t dist_phys; /* local only, like phys[] */
    /* IRQ number plus one, zero for an unused entry. No callbacks. */
    uint64_t gic_version, list[4], queued;
#ifdef AGENTOS_GUEST_FP_TEST
    uint32_t pending[64];
#else
    uint64_t pending[64];
#endif
    /* Guest MAC in wire byte order, carrier and VIRTIO_NET_F_STATUS. */
    uint8_t net_mac[6], net_up, net_status;
#ifdef AGENTOS_GUEST_FP_TEST
    uint64_t fp[66]; /* Q0..31, FPCR, FPSR, little endian */
#endif
} guest_export_t;
/* Receiver only. Cleared on every SUBMIT before state validation. The
 * stopped controller may read this after REJECT or successful readback.
 * No part of this diagnostic is a checkpoint input or authorizes import. */
#define IMPORT_VOLUME_VA (EXPORT_VA + 505u * 8u)
typedef struct {
    uint64_t read_ticks;
    uint8_t observed[16];
} import_volume_sample_t;
_Static_assert(sizeof(guest_export_t) <= 505 * 8 &&
               sizeof(import_volume_sample_t) == 3 * 8, "import sample layout");
/* Source-only diagnostics in the last word of the private page. Never
 * part of the serialized checkpoint. Zero on every admitted export. */
enum export_reason {
    EXPORT_OK = 0, EXPORT_ABI = 1, EXPORT_USER_REGS = 2, EXPORT_SYS_REGS = 3,
    EXPORT_IRQ = 4, EXPORT_BLOCK_BUSY = 5, EXPORT_BLOCK_STATE = 6,
    EXPORT_NET_STATE = 7, EXPORT_CONSOLE_STATE = 8, EXPORT_LINK = 9,
    EXPORT_CLOCK = 10, EXPORT_FP_CONTEXT = 11, EXPORT_TIMER = 12,
};
#define EXPORT_REASON_VA (EXPORT_VA + 511u * 8u)
/* Local v7 diagnostic only, outside the wire image. Odd while waiting
 * after a busy refusal, subsequent even value on observed quiescence.
 * Never authorizes a cut. Another request may already have arrived. */
#define EXPORT_BLOCK_HINT_VA (EXPORT_VA + 510u * 8u)
/* Source-only QEMU v7 retry hint. Zero on admission. Odd on refusal,
 * next even value after a timer maintenance exit following resume.
 * Outside all guest state and independent of block completion. */
#define EXPORT_TIMER_HINT_VA (EXPORT_VA + 509u * 8u)
/* Local source statistic only, never consumed on import. */
#define EXPORT_CONSOLE_COALESCED_VA (EXPORT_VA + 508u * 8u)
_Static_assert(sizeof(guest_export_t) <= 508 * 8, "export page overflow");
#ifdef AGENTOS_GUEST_EL0_TEST
_Static_assert(__builtin_offsetof(guest_export_t, sys[seL4_VCPUReg_CNTV_CTL]) == 319 * 8,
               "update v7 source timer preflight");
#endif
_Static_assert(sizeof(seL4_UserContext) == 36 * 8 && seL4_VCPUReg_Num == 24,
               "update the capture ABI for this kernel");

#ifdef AGENTOS_GUEST_EXPORT_TEST
struct virtio_device;
struct virtio_device *export_block_idle(void);
struct virtio_device *export_block_probe(bool *busy);
struct virtio_device *export_net(void);
bool export_net_link(guest_export_t *out);
bool import_net_compatible(const guest_export_t *in);
void import_net_status(uint8_t negotiated);
struct virtio_device *export_console(void);
void import_console_cursor(uint16_t used);
#endif

/* Receiver-only use of valid in the private v5 test page. The host
 * publishes user..virtual_ticks while the board is stopped. The destination's
 * frame map is never supplied by the source. READY -> SUBMIT ->
 * REJECT (may retry) or APPLY (terminal error or valid=1 readback).
 * After raw readback, REBASE -> REBASED translates time while stopped.
 * The stopped and offline test images have no activation transition. */
#define IMPORT_READY 2u
#define IMPORT_SUBMIT 3u
#define IMPORT_REJECT 4u
#define IMPORT_APPLY 5u
#define IMPORT_REBASE 6u
#define IMPORT_REBASED 7u
#define IMPORT_FAILED 8u
/* Only the disposable execution experiment accepts this after REBASED. */
#define IMPORT_EXECUTE 9u
#define IMPORT_RUNNING 10u
/* Optional one-shot v7 recovery audit. Both requests return REBASED
 * on a fresh export. Only the negative test changes the actual timer. */
#define IMPORT_RESAMPLE 12u
#define IMPORT_DAMAGE_TIMER 13u
#ifdef AGENTOS_GUEST_EL0_TEST
_Static_assert(__builtin_offsetof(guest_export_t, sys[seL4_VCPUReg_CNTVOFF]) == 321 * 8 &&
               sizeof(guest_export_t) == 505 * 8, "update v7 recovery readback");
#endif
#ifdef AGENTOS_GUEST_EXECUTE_TEST
/* Post-import only. EXPORT_DIST_VA has already been consumed and wiped.
 * Read-only to the trusted observer. Single producer publishes an immutable
 * prefix. No capabilities, addresses, guest memory or packet contents. */
#define RX_TRACE_MAGIC 0x414f535258303031ULL
typedef struct {
    uint64_t counter;
    uint16_t rx, tx;
    uint8_t status, slots, pending, reason;
} rx_sample_t;
typedef struct {
    uint64_t magic;
    uint32_t count, lost;
    rx_sample_t samples[255];
} rx_trace_t;
_Static_assert(sizeof(rx_sample_t) == 16 && sizeof(rx_trace_t) == 4096, "RX trace layout");
#endif
_Static_assert(__builtin_offsetof(guest_export_t, user) == 263 * 8 &&
               __builtin_offsetof(guest_export_t, counter_hz) == 392 * 8 &&
               __builtin_offsetof(guest_export_t, expected_instance) == 397 * 8 &&
               __builtin_offsetof(guest_export_t, dist_phys) == 399 * 8 &&
#ifdef AGENTOS_GUEST_FP_TEST
               __builtin_offsetof(guest_export_t, net_mac) == 438 * 8 &&
               __builtin_offsetof(guest_export_t, fp) == 439 * 8 &&
               sizeof(guest_export_t) == 505 * 8, "v6 layout");
#else
               __builtin_offsetof(guest_export_t, net_mac) == 470 * 8 &&
               sizeof(guest_export_t) == 471 * 8, "v5 layout");
#endif
