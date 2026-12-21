// SPDX-License-Identifier: BSD-2-Clause
// Diagnostic composition only. No MMIO, DMA or physical IRQs.
#include <microkit.h>
#include <platform/log_ring.h>

enum { SAMPLE = 1, ACK, DENIED, RETRY, COUNT = 128 };
void notified(microkit_channel ch) { (void)ch; }

#define PRIVATE_WORD (*(volatile uint64_t *)0x4000000u)
#define SENTINEL (*(volatile uint64_t *)0x4001000u)
#define PATTERN UINT64_C(0x153d9429861207ab)

#define PROGRESS ((uint64_t *)0x4002000u)
#if defined(role_spinner)
void init(void)
{
    for (uint64_t i = 1; ; ++i) {
        __atomic_store_n(PROGRESS, i, __ATOMIC_RELAXED);
        if (!(i & 0xffffffu)) microkit_dbg_puts("ARM spinner tick\n");
    }
}
#elif defined(role_reader)
void init(void)
{
    (void)PRIVATE_WORD;
    microkit_dbg_puts("agentOS ARM private read FAILED\n");
}
#elif defined(role_writer)
void init(void)
{
    if (SENTINEL == PATTERN) SENTINEL = 0;
    microkit_dbg_puts("agentOS ARM read-only write FAILED\n");
}
#elif defined(role_observer)
static unsigned next;
static unsigned stopped;
static uint64_t observed;
static aos_log_ring_t ring = { .magic = AOS_LOG_MAGIC };

void init(void)
{
    PRIVATE_WORD = ~PATTERN;
    SENTINEL = PATTERN;
    microkit_dbg_puts("agentOS ARM observer ready\n");
}

seL4_Bool fault(microkit_child child, microkit_msginfo msg, microkit_msginfo *reply)
{
    (void)reply;
    if ((child != 1 && child != 2) || (stopped & child) ||
        microkit_msginfo_get_label(msg) != seL4_Fault_VMFault ||
        microkit_msginfo_get_count(msg) != seL4_VMFault_Length ||
        microkit_mr_get(seL4_VMFault_PrefetchFault) ||
        microkit_mr_get(seL4_VMFault_Addr) != (child == 1 ? 0x4000000u : 0x4001000u) ||
        ((microkit_mr_get(seL4_VMFault_FSR) >> 6) & 1u) != (child == 2)) {
        stopped = 4;
        microkit_dbg_puts("agentOS ARM fault attribution FAILED\n");
        return seL4_False;
    }
    microkit_pd_stop(child);
    stopped |= child;
    if (stopped == 3)
        microkit_dbg_puts("agentOS ARM stopped reader=1 writer=2\n");
    return seL4_False;
}

microkit_msginfo protected(microkit_channel ch, microkit_msginfo m)
{
    if (stopped != 3 || PRIVATE_WORD != ~PATTERN || SENTINEL != PATTERN ||
        ch || microkit_msginfo_get_label(m) != SAMPLE ||
        microkit_msginfo_get_count(m) != 1 || next >= COUNT ||
        microkit_mr_get(0) != next)
        return microkit_msginfo_new(DENIED, 0);
    // The worker has no mapping of the counter. Until suspension, each
    // of its first three successful calls requires fresh child work.
    uint64_t progress = __atomic_load_n(PROGRESS, __ATOMIC_RELAXED);
    if (next < 3) {
        if (progress == observed) return microkit_msginfo_new(RETRY, 0);
        if (progress < observed) return microkit_msginfo_new(DENIED, 0);
        observed = progress;
        if (next == 2) {
            microkit_pd_stop(3);
            microkit_dbg_puts("agentOS ARM spinner stopped samples=3\n");
        }
    } else if (progress != observed) {
        return microkit_msginfo_new(DENIED, 0);
    }
    // Intentionally never drain. Verify the exact loss boundary.
    uint32_t written = aos_log_ring_write(&ring, "0123456789abcdef0123456789abcdef");
    if (written != (next == COUNT - 1 ? 15u : 32u))
        return microkit_msginfo_new(DENIED, 0);
    microkit_mr_set(0, ~(seL4_Word)next);
    microkit_mr_set(1, ring.lost_writes);
    next++;
    return microkit_msginfo_new(ACK, 2);
}
#else
static int denied(unsigned len)
{
    microkit_mr_set(0, 0);
    microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(SAMPLE, len));
    return microkit_msginfo_get_label(m) == DENIED && !microkit_msginfo_get_count(m);
}

void init(void)
{
    microkit_dbg_puts("agentOS ARM worker entered\n");
    if (!denied(0)) goto fail;
    for (unsigned i = 0; i < COUNT; ++i) {
        if (i == 1 && !denied(1)) goto fail;
        microkit_msginfo m;
        do {
            microkit_mr_set(0, i);
            m = microkit_ppcall(0, microkit_msginfo_new(SAMPLE, 1));
        } while (i < 3 && microkit_msginfo_get_label(m) == RETRY &&
                 !microkit_msginfo_get_count(m));
        if (microkit_msginfo_get_label(m) != ACK || microkit_msginfo_get_count(m) != 2 ||
            microkit_mr_get(0) != ~(seL4_Word)i || microkit_mr_get(1) != (i == COUNT - 1))
            goto fail;
    }
    microkit_dbg_puts("agentOS ARM " BOARD_ID " PASS calls=128 denied=2 lost=1\n");
    return;
fail:
    microkit_dbg_puts("agentOS ARM probe FAILED\n");
}
#endif
