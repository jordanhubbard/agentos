// SPDX-License-Identifier: BSD-2-Clause
// Diagnostic composition only. No MMIO, DMA or physical IRQs.
#include <microkit.h>
#include <platform/log_ring.h>

#include <arm_probe_audit.h>
#if !defined(role_successor)
void notified(microkit_channel ch) { (void)ch; }
#endif

#define PRIVATE_WORD (*(volatile uint64_t *)0x4000000u)
#define SENTINEL (*(volatile uint64_t *)0x4001000u)
#define PATTERN UINT64_C(0x153d9429861207ab)
#define FRESH ((volatile uint64_t *)0x4003000u)

#if defined(role_worker) || defined(role_successor) || defined(role_collector)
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
// The observer is the only writer. No client can name a trace frame.
// Saturate at the sequence limit rather than alias an expired cursor.
static arm_probe_event_t events[AUDIT_DEPTH];
static uint64_t newest;

static void record(unsigned actor, unsigned op, unsigned result)
{
    if (newest == UINT64_MAX) return;
    events[newest % AUDIT_DEPTH] = (arm_probe_event_t){actor, op, result};
    newest++;
}

static microkit_msginfo read_event(microkit_msginfo m)
{
    if (microkit_msginfo_get_label(m) != AUDIT_READ || microkit_msginfo_get_count(m) != 1)
        return microkit_msginfo_new(DENIED, 0);
    uint64_t seq = microkit_mr_get(0);
    if (!seq || seq > newest || newest - seq >= AUDIT_DEPTH)
        return microkit_msginfo_new(DENIED, 0);
    const arm_probe_event_t *e = &events[(seq - 1) % AUDIT_DEPTH];
    microkit_mr_set(0, seq);
    microkit_mr_set(1, newest);
    microkit_mr_set(2, newest > AUDIT_DEPTH ? newest - AUDIT_DEPTH : 0);
    microkit_mr_set(3, e->actor);
    microkit_mr_set(4, e->operation);
    microkit_mr_set(5, e->outcome);
    return microkit_msginfo_new(ACK, AUDIT_WORDS);
}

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
    record(turnover ? ACTOR_WORKER : child == 1 ? ACTOR_READER : ACTOR_WRITER, FAULT_STOP, ACK);
    if (turnover) {
        microkit_dbg_puts("agentOS ARM worker stopped id=4 write fault\n");
        microkit_notify(1);
    }
    if (stopped == 3)
        microkit_dbg_puts("agentOS ARM stopped reader=1 writer=2\n");
    return seL4_False;
}

static microkit_msginfo service(microkit_channel ch, microkit_msginfo m)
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
            record(ACTOR_SPINNER, CPU_STOP, ACK);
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

microkit_msginfo protected(microkit_channel ch, microkit_msginfo m)
{
    if (ch == AUDIT_CHANNEL) return read_event(m);
    if (ch > 1) return microkit_msginfo_new(DENIED, 0);
    seL4_Word op = microkit_msginfo_get_label(m);
    microkit_msginfo response = service(ch, m);
    unsigned result = microkit_msginfo_get_label(response);
    // A progress poll with no new work is not a completed sample.
    if (result != RETRY)
        record(ch ? ACTOR_SUCCESSOR : ACTOR_WORKER,
               op == SAMPLE || op == RETIRE || op == CLAIM || op == SWAP ||
               op == AUDIT_READ ? op : 0, result);
    return response;
}
#elif defined(role_collector)
static const arm_probe_event_t expected[] = {
    {ACTOR_WORKER, SWAP, ACK}, {ACTOR_WORKER, SWAP, ACK},
    {ACTOR_WORKER, RETIRE, ACK}, {ACTOR_WORKER, RETIRE, DENIED},
    {ACTOR_WORKER, SWAP, DENIED}, {ACTOR_WORKER, SWAP, DENIED},
    {ACTOR_WORKER, CLAIM, DENIED}, {ACTOR_WORKER, FAULT_STOP, ACK},
    {ACTOR_SUCCESSOR, SWAP, DENIED}, {ACTOR_SUCCESSOR, CLAIM, DENIED},
    {ACTOR_SUCCESSOR, CLAIM, ACK}, {ACTOR_SUCCESSOR, CLAIM, DENIED},
    {ACTOR_SUCCESSOR, SWAP, ACK}, {ACTOR_SUCCESSOR, SWAP, DENIED},
    {ACTOR_SUCCESSOR, SWAP, ACK}, {ACTOR_SUCCESSOR, AUDIT_READ, DENIED},
};
_Static_assert(sizeof(expected) / sizeof(expected[0]) == AUDIT_DEPTH, "audit coverage");

void init(void)
{
    // Two faults, one CPU stop, COUNT samples, two negative samples and
    // a forbidden worker read precede the retained turnover events.
    const unsigned lost = COUNT + 6, total = lost + AUDIT_DEPTH;
#ifdef AUDIT_PRESSURE
    // Poll without yielding. Event four is the first accepted sample,
    // after two faults and the worker's malformed request.
    int seen = 0;
    for (unsigned i = 1;; i++) {
        unsigned seq = seen ? total : 4;
        microkit_mr_set(0, seq);
        microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(AUDIT_READ, 1));
        if (microkit_msginfo_get_label(m) == ACK) {
            if (microkit_msginfo_get_count(m) != AUDIT_WORDS || microkit_mr_get(0) != seq)
                goto fail;
            if (seen) break;
            if (microkit_mr_get(1) >= 4 + AUDIT_DEPTH || microkit_mr_get(2) ||
                microkit_mr_get(3) != ACTOR_WORKER || microkit_mr_get(4) != SAMPLE ||
                microkit_mr_get(5) != ACK) goto fail;
            seen = 1;
            microkit_dbg_puts("agentOS ARM collector observed sample=0\n");
        } else if (microkit_msginfo_get_label(m) != DENIED || microkit_msginfo_get_count(m)) {
            goto fail;
        }
        if (!(i % 4096)) microkit_dbg_puts("agentOS ARM collector batch=4096\n");
    }
#endif
    microkit_msginfo bad = microkit_ppcall(0, microkit_msginfo_new(AUDIT_READ, 0));
    if (microkit_msginfo_get_label(bad) != DENIED || microkit_msginfo_get_count(bad) ||
        !exchange(AUDIT_READ, 0, DENIED) || !exchange(AUDIT_READ, lost, DENIED) ||
        !exchange(AUDIT_READ, total + 1, DENIED) || !swap(2, PATTERN, 0, 0)) goto fail;
    for (unsigned i = 0; i < AUDIT_DEPTH; i++) {
        unsigned seq = lost + 1 + i;
        microkit_mr_set(0, seq);
        microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(AUDIT_READ, 1));
        if (microkit_msginfo_get_label(m) != ACK || microkit_msginfo_get_count(m) != AUDIT_WORDS ||
            microkit_mr_get(0) != seq || microkit_mr_get(1) != total || microkit_mr_get(2) != lost ||
            microkit_mr_get(3) != expected[i].actor || microkit_mr_get(4) != expected[i].operation ||
            microkit_mr_get(5) != expected[i].outcome) goto fail;
    }
    microkit_dbg_puts("agentOS ARM audit first=135 last=150 overwritten=134 tenants=denied mutation=denied\n");
    microkit_dbg_puts("agentOS ARM " BOARD_ID " PASS calls=128 denied=2 lost=1\n");
    return;
fail:
    microkit_dbg_puts("agentOS ARM audit FAILED\n");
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
        !swap(2, 0, ~PATTERN, 1) || !exchange(AUDIT_READ, 149, DENIED) || FRESH[0] != PATTERN) goto fail;
    microkit_dbg_puts("agentOS ARM successor epoch=2 clean=4096 stale=denied replay=denied\n");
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
    if (!exchange(AUDIT_READ, 133, DENIED) || !swap(1, PATTERN, 0, 1) || !swap(1, PATTERN, PATTERN, 1) ||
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
