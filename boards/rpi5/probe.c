// SPDX-License-Identifier: BSD-2-Clause
// Diagnostic composition only. No MMIO, DMA or physical IRQs.
#include <microkit.h>
#include <platform/log_ring.h>

enum { SAMPLE = 1, ACK, DENIED, RETRY, RETIRE, CLAIM, SWAP, COUNT = 128 };
#if !defined(role_successor)
void notified(microkit_channel ch) { (void)ch; }
#endif

#define PRIVATE_WORD (*(volatile uint64_t *)0x4000000u)
#define SENTINEL (*(volatile uint64_t *)0x4001000u)
#define PATTERN UINT64_C(0x153d9429861207ab)
#define FRESH ((volatile uint64_t *)0x4003000u)

#if defined(role_worker) || defined(role_successor)
static int exchange(unsigned op, unsigned epoch, unsigned expected)
{
    microkit_mr_set(0, epoch);
    microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(op, 1));
    return microkit_msginfo_get_label(m) == expected && !microkit_msginfo_get_count(m);
}

static int swap(unsigned epoch, uint64_t value, uint64_t previous, int allowed)
{
    microkit_mr_set(0, epoch);
    microkit_mr_set(1, value);
    microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(SWAP, 2));
    if (!allowed)
        return microkit_msginfo_get_label(m) == DENIED && !microkit_msginfo_get_count(m);
    return microkit_msginfo_get_label(m) == ACK && microkit_msginfo_get_count(m) == 1 &&
           microkit_mr_get(0) == previous;
}
#endif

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
static unsigned retired;
static unsigned claimed;
static uint64_t slot;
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
    int turnover = child == 4 && stopped == 3 && retired;
    if ((!turnover && child != 1 && child != 2) || (stopped & child) ||
        microkit_msginfo_get_label(msg) != seL4_Fault_VMFault ||
        microkit_msginfo_get_count(msg) != seL4_VMFault_Length ||
        microkit_mr_get(seL4_VMFault_PrefetchFault) ||
        microkit_mr_get(seL4_VMFault_Addr) != (turnover ? 0x4003000u :
                                              child == 1 ? 0x4000000u : 0x4001000u) ||
        ((microkit_mr_get(seL4_VMFault_FSR) >> 6) & 1u) != (child != 1)) {
        stopped = ~0u;
        microkit_dbg_puts("agentOS ARM fault attribution FAILED\n");
        return seL4_False;
    }
    microkit_pd_stop(child);
    stopped |= child;
    if (turnover) {
        microkit_dbg_puts("agentOS ARM worker stopped id=4 write fault\n");
        microkit_notify(1);
    }
    if (stopped == 3)
        microkit_dbg_puts("agentOS ARM stopped reader=1 writer=2\n");
    return seL4_False;
}

microkit_msginfo protected(microkit_channel ch, microkit_msginfo m)
{
    if (PRIVATE_WORD != ~PATTERN || SENTINEL != PATTERN)
        return microkit_msginfo_new(DENIED, 0);
    if (microkit_msginfo_get_label(m) == SWAP) {
        if (microkit_msginfo_get_count(m) != 2 ||
            !(retired ? (ch == 1 && claimed && stopped == 7 && microkit_mr_get(0) == 2)
                      : (ch == 0 && stopped == 3 && microkit_mr_get(0) == 1)))
            return microkit_msginfo_new(DENIED, 0);
        microkit_mr_set(0, slot);
        slot = microkit_mr_get(1);
        return microkit_msginfo_new(ACK, 1);
    }
    if (microkit_msginfo_get_count(m) != 1)
        return microkit_msginfo_new(DENIED, 0);
    // Channel identity is supplied by Microkit. Guessing the next
    // generation cannot substitute for the successor's endpoint.
    if (retired) {
        if (ch != 1 || stopped != 7 || claimed || microkit_msginfo_get_label(m) != CLAIM ||
            microkit_mr_get(0) != 2 || __atomic_load_n(PROGRESS, __ATOMIC_RELAXED) != observed)
            return microkit_msginfo_new(DENIED, 0);
        claimed = 1;
        return microkit_msginfo_new(ACK, 0);
    }
    if (!ch && stopped == 3 && next == COUNT && microkit_msginfo_get_label(m) == RETIRE &&
        microkit_mr_get(0) == 1) {
        slot = 0;
        retired = 1;
        return microkit_msginfo_new(ACK, 0);
    }
    if (stopped != 3 ||
        ch || microkit_msginfo_get_label(m) != SAMPLE ||
        next >= COUNT ||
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
#elif defined(role_successor)
void init(void) {}

void notified(microkit_channel ch)
{
    if (ch) goto fail;
    for (unsigned i = 0; i < 4096 / sizeof(*FRESH); ++i)
        if (FRESH[i] != 0) goto fail;
    FRESH[0] = PATTERN;
    if (!swap(2, PATTERN, 0, 0) || !exchange(CLAIM, 1, DENIED) ||
        !exchange(CLAIM, 2, ACK) || !exchange(CLAIM, 2, DENIED) ||
        !swap(2, ~PATTERN, 0, 1) || !swap(1, PATTERN, 0, 0) ||
        !swap(2, 0, ~PATTERN, 1) || FRESH[0] != PATTERN) goto fail;
    microkit_dbg_puts("agentOS ARM successor epoch=2 clean=4096 stale=denied replay=denied\n");
    microkit_dbg_puts("agentOS ARM " BOARD_ID " PASS calls=128 denied=2 lost=1\n");
    return;
fail:
    microkit_dbg_puts("agentOS ARM successor FAILED\n");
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
    if (!swap(1, PATTERN, 0, 1) || !swap(1, PATTERN, PATTERN, 1) ||
        !exchange(RETIRE, 1, ACK) || !exchange(RETIRE, 1, DENIED) ||
        !swap(1, PATTERN, 0, 0) || !swap(2, PATTERN, 0, 0) ||
        !exchange(CLAIM, 2, DENIED)) goto fail;
    microkit_dbg_puts("agentOS ARM retired epoch=1 replay=denied forge=denied\n");
    FRESH[0] = ~PATTERN;
    microkit_dbg_puts("agentOS ARM successor write FAILED\n");
fail:
    microkit_dbg_puts("agentOS ARM probe FAILED\n");
}
#endif
