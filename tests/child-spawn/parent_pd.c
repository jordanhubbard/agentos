/*
 * parent_pd.c — child-spawn demonstration pair: parent side (test image
 * only).
 *
 * Built only under AGENTOS_CHILD_SPAWN_TEST (see system_desc_aarch64.c and
 * the root-task Makefile); absent from the default PD set. Exercises
 * libs/pd-support/child_spawn.c end-to-end against a real seL4 target, and
 * is the PD that emits three of T6 Task 3's four probe markers. The
 * fourth, Probe 2, is emitted by the ROOT TASK instead, because a PD
 * reporting that its own child faulted is not evidence of anything. That
 * separation is now enforced by the kernel, not just by convention: this
 * PD holds no capability to root's fault endpoint at all. It hands its
 * child's TCB to root over a separate installer endpoint
 * (AOS_CHILD_SPAWN_INSTALL_EP_SLOT) and root installs its own badged
 * fault-handler capability on that TCB, so the Probe 2 marker can only be
 * produced by a real kernel fault IPC. What this PD still chooses is
 * WHICH of its threads carries that handler -- see the oracle comment in
 * main.c's AGENTOS_CHILD_SPAWN_TEST ROOT_PROBE_* block for the residual
 * that leaves.
 *
 *   1. Retype, from the pool root granted this PD at boot
 *      (AOS_CHILD_SPAWN_POOL_SLOT), the two objects this demo endows: a
 *      Notification, and a "gift" frame the Probe 1 pattern is written
 *      into. Both are freshly retyped here, so this PD holds them at full
 *      rights and every endowment below is a strict narrowing of
 *      something it really does hold.
 *   2. Retype one more frame from the same pool, temporarily map it into
 *      THIS PD's own VSpace, copy the child's image bytes in (already
 *      part of this PD's own verified ELF -- see
 *      __child_spawn_payload_start/end below), and unmap it. This and the
 *      gift-frame write are the only places in the whole demo that read or
 *      write the child's pages; aos_child_spawn() itself never does.
 *   3. PROBE 3 -- run a deliberately doomed spawn first. Its endowment
 *      names AOS_CHILD_SPAWN_ABSENT_SLOT, a permanently empty slot in this
 *      PD's own CNode, while its parent_holdings declaration claims a
 *      capability is there. Task 1's validator passes it, because
 *      parent_holdings is this PD's own ASSERTION and not an independent
 *      measurement (see child_spawn.h's doc comment on that field) -- the
 *      lie survives exactly as far as seL4_CNode_Mint, which resolves the
 *      slot and refuses. Assert that the first mint's success did not save
 *      the spawn, that nothing was left staged, that no signal ever
 *      arrived, and that the endowment ledger is still empty.
 *   4. PROBES 1/2/4 -- run the real spawn. Declare parent_holdings (this
 *      PD's own assertion of what it holds, not independently measured --
 *      true here because both objects were just freshly retyped) and
 *      endow a Signal-only derivative of the Notification plus a
 *      read/write derivative of the gift frame, which is also mapped into
 *      the child's VSpace before it starts. Wait for the child to signal,
 *      then map this PD's OWN capability to the gift frame back into its
 *      own VSpace and verify the child's response byte for byte --
 *      including that the physical address the CHILD reported for its own
 *      endowed frame capability matches the one this PD sees.
 *   5. PROBE 4 -- merge the endowment-delta ledger aos_child_spawn()
 *      appended to into a T4 authority snapshot and print it. A report,
 *      not a proof: see platform/endow_ledger.h.
 *
 * Copyright (c) 2026 The agentOS Project
 * SPDX-License-Identifier: BSD-2-Clause
 */
#include <sel4/sel4.h>

#include <platform/authority.h>
#include <platform/endow_ledger.h>
#include <platform/log_ring.h>

#include "boot_info.h" /* AGENTOS_MEMORY_FENCE() */
#include "child_spawn.h"
#include "contracts/child_spawn_contract.h"
#include "sel4_ipc.h"
#include "serial_log.h"
#include "contracts/serial_status_frame.h"

static serial_log_t log_channel = {.ep = PD_CNODE_SLOT_SERIAL_EP};

/*
 * The parent's own endowment-delta ledger and the authority snapshot it is
 * rendered through. Statics, not stack: this PD's stack is 16 KiB and the
 * snapshot alone is ~2 KiB. Both are this PD's private memory -- nothing
 * else in the system can read or write them, which is also exactly why
 * they are a self-REPORT and not evidence (platform/endow_ledger.h).
 */
static aos_endow_ledger_t       g_ledger;
static aos_authority_snapshot_t g_snapshot;
static char                     g_report[512];

/*
 * The child's loadable image bytes, linked directly into THIS PD's own
 * ELF by the Makefile's AGENTOS_CHILD_SPAWN_TEST objcopy rule (see
 * child_spawn.h's file header and tests/child-spawn/child_pd.c). These
 * symbols are the exact bytes T3 verifies as part of child_spawn_parent's
 * own ELF -- nothing in this file fetches an image from anywhere else.
 */
extern const uint8_t __child_spawn_payload_start[];
extern const uint8_t __child_spawn_payload_end[];

static void park(void)
{
    for (;;) {
        __asm__ volatile("wfe" ::: "memory");
    }
}

/* Report and stop. Every failure in this file is fatal: a partially
 * completed proof that keeps going would let a later marker appear
 * without the earlier one being true. */
/* Keep the serial failure reporter out of the per-call validation path. */
static __attribute__((cold, noinline)) void fail(const char *message)
{
    serial_log_puts(&log_channel, message);
    park();
}

/*
 * Map `frame` at this PD's scratch VA, using the PD's own bounded-retry
 * page-table allocator. Only the FIRST call retypes page tables; later
 * calls at the same VA reuse them, which is why one aos_pt_scratch_t with
 * four slots covers every mapping this file makes.
 */
static aos_pt_scratch_t g_pt_scratch;

static seL4_Error scratch_map(seL4_CPtr frame)
{
    return aos_pt_map_retrying(&g_pt_scratch, frame,
                                AOS_CHILD_SPAWN_SELF_VSPACE_SLOT,
                                AOS_CHILD_SPAWN_PARENT_SCRATCH_VA);
}

/* Emit "<prefix>D<err>-<step>-<endow index>\n" in ONE serial_log_puts call,
 * so there is exactly one seL4_Call to serial_pd on a failure path.
 * result.error/.failed_step are debugging breadcrumbs, not a stable ABI
 * (see child_spawn.h). */
static void report_spawn_failure(const aos_child_spawn_result_t *result)
{
    char dbuf[16];
    seL4_Word e = (seL4_Word)(-result->error);
    seL4_Word s = result->failed_step;
    seL4_Word fi = result->failed_endow_index;
    seL4_Word i = 0;
    dbuf[i++] = 'D';
    dbuf[i++] = (char)('0' + (e / 10u) % 10u);
    dbuf[i++] = (char)('0' + (e % 10u));
    dbuf[i++] = '-';
    dbuf[i++] = (char)('0' + (s / 10u) % 10u);
    dbuf[i++] = (char)('0' + (s % 10u));
    dbuf[i++] = '-';
    dbuf[i++] = (char)('0' + (fi / 10u) % 10u);
    dbuf[i++] = (char)('0' + (fi % 10u));
    dbuf[i++] = '\n';
    dbuf[i] = '\0';
    serial_log_puts(&log_channel, dbuf);
}

/* Test only the dedicated pool. Never revoke a shared allocator. Ask
 * seL4 to resolve the old source, using a known empty destination. */
static void require_absent(seL4_CPtr cnode, seL4_CPtr slot, unsigned bits)
{
    if (seL4_CNode_Copy(AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
            AOS_CHILD_SPAWN_ABSENT_SLOT, AOS_CHILD_SPAWN_PARENT_CNODE_BITS,
            cnode, slot, bits, seL4_AllRights) != seL4_FailedLookup) {
        fail("[child-spawn-parent] FAIL unexpected capability\n");
    }
}

/* Keep both sides of the timing comparison on the same full-frame path.
 * A short reply can leave stale request words in the IPC buffer.
 * Inline so callers can discard unused decoded fields after checking
 * all eight wire words. RX and residue checks still use the full reply. */
static inline __attribute__((always_inline)) void status_call(const sel4_msg_t *req, sel4_msg_t *rep)
{
    _Static_assert(_SEL4_MR_COUNT == 8 && sizeof(seL4_Word) == 8, "PL011 frame");
    uint32_t slot = serial_log_rd32(req->data, 0);
    /* Use the SDK IPC buffer directly for word stores. Volatile prevents
     * vector staging through the stack on strict-alignment Arm builds. */
    serial_status_request(MSG_SERIAL_STATUS, slot, seL4_GetIPCBuffer()->msg);
    seL4_MessageInfo_t info = seL4_Call(log_channel.ep,
        seL4_MessageInfo_new(MSG_SERIAL_STATUS, 0, 0, _SEL4_MR_COUNT));
    uint64_t mr[8];
    for (unsigned i = 0; i < 8; ++i) mr[i] = seL4_GetMR(i);
    if (!serial_status_frame_valid(seL4_MessageInfo_get_label(info),
            seL4_MessageInfo_get_length(info), seL4_MessageInfo_get_extraCaps(info),
            seL4_MessageInfo_get_capsUnwrapped(info), mr))
        fail("[child-spawn-parent] FAIL noncanonical serial status reply\n");
#ifdef AGENTOS_TRACE_FIXED_PRESSURE
    if (mr[0] == SEL4_ERR_OK && !serial_status_idle_slot(mr))
        fail("[child-spawn-parent] FAIL unexpected idle slot status\n");
#endif
    rep->opcode = (uint32_t)mr[0];
    rep->length = (uint32_t)mr[1];
    __builtin_memcpy(rep->data, mr + 2, sizeof(rep->data));
}

/* Query the existing UART service while this parent's private untyped
 * pool is exhausted. No additional mapping or endpoint is needed. */
static uint32_t samples[AOS_CHILD_GENERATIONS][2];
/* Wall time includes descheduling at any boundary. Emit phase breakdowns
 * only after the measurements so output cannot perturb later probes. */
struct peer_timing {
    uint64_t generation, ipc, producer, notify, total;
};
static struct peer_timing slowest[2];
#ifdef AGENTOS_TRACE_BATCH
static uint32_t batch_samples[AOS_CHILD_GENERATIONS][2];
#ifdef AGENTOS_TRACE_PAIRED
_Static_assert(AOS_CHILD_GENERATIONS == 100, "p99 is the second largest of 100");
static struct peer_timing second[2];
static uint32_t ipc_ticks[AOS_CHILD_GENERATIONS][2];

/* Rank after the last generation. Preserve first occurrence for ties. */
static void rank_direct_calls(void)
{
    for (unsigned i = 0; i < AOS_CHILD_GENERATIONS; ++i) {
        for (unsigned mode = 0; mode < 2; ++mode) {
            uint32_t total = samples[i][mode], ipc = ipc_ticks[i][mode];
            struct peer_timing t = { i + 1u, ipc, total - ipc, 0, total };
            if (total > slowest[mode].total) {
                second[mode] = slowest[mode];
                slowest[mode] = t;
            } else if (total > second[mode].total) {
                second[mode] = t;
            }
        }
    }
}
static uint64_t pending_since;
#ifdef AGENTOS_TRACE_EARLY
struct early_trace { uint32_t at, age, resumed, consumed; };
static struct early_trace early[AOS_CHILD_GENERATIONS];
#endif
static uint32_t drain_ticks[AOS_CHILD_GENERATIONS], pair_signals;
#ifdef AGENTOS_TRACE_ADJACENT
static uint32_t windows[AOS_CHILD_GENERATIONS][2];
#endif
#endif
#endif

static uint64_t ticks(void)
{
    uint64_t t;
    __asm__ volatile("isb; mrs %0, cntpct_el0; isb" : "=r"(t) :: "memory");
    return t;
}

/* serial_log_puts flushes even without a newline. A separate prefix
 * request lets another writer split the row. The longest row contains
 * at most five u64 fields or eight u32 fields including separators. */
static void begin_numeric_row(const char *prefix)
{
    enum { suffix_max = 5u * 20u + 5u };
    _Static_assert(SERIAL_MAX_WRITE_BYTES > suffix_max, "numeric report capacity");
    if (log_channel.used) serial_log_flush(&log_channel);
    while (*prefix) {
        if (log_channel.used >= SERIAL_MAX_WRITE_BYTES - suffix_max || *prefix == '\n')
            fail("[child-spawn-parent] FAIL numeric prefix\n");
        serial_log_putc(&log_channel, *prefix++);
    }
}

static void decimal(uint64_t value)
{
    char digits[20];
    unsigned n = 0;
    do {
        digits[n++] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value);
    while (n) serial_log_putc(&log_channel, digits[--n]);
}

static void report_peer(const char *prefix, unsigned trace, const struct peer_timing *t)
{
    begin_numeric_row(prefix);
    decimal(t->generation);
    serial_log_putc(&log_channel, ' ');
    decimal(trace);
    serial_log_putc(&log_channel, ' ');
    decimal(t->ipc);
    serial_log_putc(&log_channel, ' ');
    decimal(t->producer);
    serial_log_putc(&log_channel, ' ');
    decimal(t->notify);
    serial_log_putc(&log_channel, '\n');
}

/* Withhold this producer's notification. Prove the real collector has
 * made no progress across a separate, validated service call. */
static void stalled_drain(sel4_msg_t *req)
{
    static char fill[AOS_LOG_DATA];
    aos_log_ring_t *ring = (void *)AOS_LOG_CLIENT_VA;
    uint64_t start = ticks();
    while (__atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE) != ring->head) {
        if (ticks() - start >= AOS_CHILD_PEER_HZ)
            fail("[child-spawn-parent] FAIL previous trace pending\n");
        seL4_Yield();
    }
    uint32_t tail = ring->head;
    for (unsigned i = 0; i < sizeof(fill)-2; i++) fill[i] = '.';
    fill[sizeof(fill)-2] = '\n';
    if (aos_log_ring_write(ring, fill) != AOS_LOG_DATA-1)
        fail("[child-spawn-parent] FAIL fill trace ring\n");
    for (unsigned i = 0; i < 32; i++)
        if (aos_log_ring_write(ring, "drop\n"))
            fail("[child-spawn-parent] FAIL overwrote retained trace\n");
    sel4_msg_t reply = {0};
    start = ticks();
    status_call(req, &reply);
    if (ticks() - start >= AOS_CHILD_PEER_HZ || reply.opcode != SEL4_ERR_OK ||
        reply.length != sizeof(struct serial_reply_status) ||
        serial_log_rd32(reply.data, 0) != SERIAL_OK ||
        serial_log_rd32(reply.data, 4) != 115200u ||
        __atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE) != tail ||
        ring->lost_writes != 32)
        fail("[child-spawn-parent] FAIL stalled collector progress\n");
    seL4_Signal(AOS_LOG_NOTIFY_CAP);
    start = ticks();
    while (__atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE) != ring->head) {
        if (ticks() - start >= 5u * AOS_CHILD_PEER_HZ)
            fail("[child-spawn-parent] FAIL collector restart\n");
        seL4_Yield();
    }
    const char recovered[] = "service progressed during stall and trace recovered\n";
    if (aos_log_ring_write(ring, recovered) != sizeof(recovered)-1)
        fail("[child-spawn-parent] FAIL collector recovery append\n");
    seL4_Signal(AOS_LOG_NOTIFY_CAP);
}

#ifdef AGENTOS_TRACE_SLICES
_Static_assert(AOS_CHILD_BATCH_SIZE == 64, "four groups of sixteen");
static uint64_t slices[AOS_CHILD_GENERATIONS][2][4];
static uint32_t signal_slices[AOS_CHILD_GENERATIONS][2];
struct status_spans { uint64_t total, maximum; unsigned slow; };
static struct status_spans spans[AOS_CHILD_GENERATIONS][2][2];

static void report_slices(unsigned generation, unsigned traced)
{
    begin_numeric_row(traced ? AOS_CHILD_TRACED_SLICES : AOS_CHILD_PLAIN_SLICES);
    decimal(generation);
    for (unsigned k = 0; k < 4; ++k) {
        serial_log_putc(&log_channel, ' ');
        decimal(slices[generation - 1][traced][k]);
    }
    serial_log_putc(&log_channel, '\n');
}
#endif

#ifdef AGENTOS_TRACE_BATCH
#ifdef AGENTOS_TRACE_EQUAL
static uint32_t controls[2][AOS_CHILD_GENERATIONS][2];

/* Both labels use this exact function. Assign labels after measurement. */
static __attribute__((noinline)) uint32_t plain_control(unsigned generation,
                                                       unsigned count, sel4_msg_t *req)
{
    serial_log_wr32(req->data, 0, log_channel.slot);
    uint64_t start = ticks();
    for (unsigned i = 0; i < count; ++i) {
        unsigned deny = count > 1 && (i + generation) % 16 == 0;
        if (count > 1) serial_log_wr32(req->data, 0, deny ? 0u : log_channel.slot);
        sel4_msg_t rep = {0};
        status_call(req, &rep);
        if (deny) {
            if (rep.opcode != SEL4_ERR_BAD_ARG || rep.length != 4u ||
                serial_log_rd32(rep.data, 0) != SERIAL_ERR_BAD_SLOT)
                fail("[child-spawn-parent] FAIL control denial\n");
        } else if (rep.opcode != SEL4_ERR_OK ||
                   rep.length != sizeof(struct serial_reply_status) ||
                   serial_log_rd32(rep.data, 0) != SERIAL_OK ||
                   serial_log_rd32(rep.data, 4) != 115200u) {
            fail("[child-spawn-parent] FAIL control status\n");
        }
    }
    uint64_t elapsed = ticks() - start;
    if (!elapsed || elapsed >= AOS_CHILD_PEER_HZ)
        fail("[child-spawn-parent] FAIL control deadline\n");
    return (uint32_t)elapsed;
}
#endif

static void batch_probe(unsigned generation, sel4_msg_t *req, unsigned first, unsigned count)
{
    aos_log_ring_t *ring = (void *)AOS_LOG_CLIENT_VA;
    char line[10 + AOS_CHILD_BATCH_SIZE + 2] = "batch 000 ";
    line[6] += generation / 100;
    line[7] += generation / 10 % 10;
    line[8] += generation % 10;
    line[10 + AOS_CHILD_BATCH_SIZE] = '\n';
    uint64_t start = ticks();
#ifndef AGENTOS_TRACE_PAIRED
    while (__atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE) != ring->head) {
        if (ticks() - start >= AOS_CHILD_PEER_HZ)
            fail("[child-spawn-parent] FAIL prior trace not drained\n");
        seL4_Yield();
    }
#endif
    for (unsigned j = first; j < first + count; ++j) {
        unsigned traced = (generation + j) & 1u;
#ifdef AGENTOS_TRACE_PAIRED
        uint64_t wake = 0, resumed = 0, expired = 0, yields = 0;
#endif
        start = ticks();
        for (unsigned i = 0; i < AOS_CHILD_BATCH_SIZE; ++i) {
#ifdef AGENTOS_TRACE_EARLY
            if (traced && !(i % 16u)) {
                struct early_trace *e = &early[generation - 1];
                if (!e->at) {
                    uint64_t age = ticks() - pending_since;
                    e->age = age;
                    if (age >= AOS_CHILD_PEER_HZ / 10u &&
                        __atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE) != ring->head) {
                        e->at = i + 1;
                        seL4_Signal(AOS_LOG_NOTIFY_CAP);
                        e->resumed = ticks() - pending_since;
                    }
                }
            }
#endif
            unsigned deny = (i + generation) % 16 == 0;
            serial_log_wr32(req->data, 0, deny ? 0u : log_channel.slot);
            sel4_msg_t rep = {0};
#ifdef AGENTOS_TRACE_SLICES
            uint64_t entry = ticks();
#endif
            status_call(req, &rep);
#ifdef AGENTOS_TRACE_SLICES
            uint64_t duration = ticks() - entry;
            struct status_spans *s = &spans[generation - 1][traced][deny];
            if (!duration || duration >= AOS_CHILD_PEER_HZ)
                fail("[child-spawn-parent] FAIL batch STATUS clock\n");
            s->total += duration;
            if (duration > s->maximum) s->maximum = duration;
            s->slow += duration >= AOS_CHILD_PEER_HZ / 40u;
#endif
            if (deny) {
                if (rep.opcode != SEL4_ERR_BAD_ARG || rep.length != 4u ||
                    serial_log_rd32(rep.data, 0) != SERIAL_ERR_BAD_SLOT)
                    fail("[child-spawn-parent] FAIL batch slot denial\n");
            } else if (rep.opcode != SEL4_ERR_OK ||
                       rep.length != sizeof(struct serial_reply_status) ||
                       serial_log_rd32(rep.data, 0) != SERIAL_OK ||
                       serial_log_rd32(rep.data, 4) != 115200u) {
                fail("[child-spawn-parent] FAIL batch status\n");
            }
            if (traced) line[10 + i] = rep.opcode == SEL4_ERR_OK ? 'A' : 'D';
#ifdef AGENTOS_TRACE_SLICES
            if (i % 16u == 15u)
                slices[generation - 1][traced][i / 16u] = ticks() - start;
#endif
        }
        if (traced) {
#ifdef AGENTOS_TRACE_PAIRED
#ifdef AGENTOS_TRACE_EARLY
            if (__atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE) == ring->head)
                early[generation - 1].consumed = ticks() - pending_since;
#endif
            if (aos_log_ring_append(ring, line, sizeof(line)-1u) != sizeof(line)-1u)
                fail("[child-spawn-parent] FAIL batch write\n");
            ++pair_signals;
            wake = ticks();
#else
            if (aos_log_ring_write(ring, line) != sizeof(line)-1u)
                fail("[child-spawn-parent] FAIL batch write\n");
#endif
            seL4_Signal(AOS_LOG_NOTIFY_CAP);
#ifdef AGENTOS_TRACE_PAIRED
            resumed = ticks();
#endif
            while (__atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE) != ring->head) {
#ifdef AGENTOS_TRACE_PAIRED
                /* The direct publication and any intervening plain
                 * batch already consumed part of this deadline. */
                uint64_t age = ticks() - pending_since;
                if (age >= AOS_CHILD_PEER_HZ) {
                    expired = age;
                    break;
                }
                ++yields;
#else
                if (ticks() - start >= AOS_CHILD_PEER_HZ) break;
#endif
                seL4_Yield();
            }
        }
        uint64_t finished = ticks();
        uint64_t elapsed = finished - start;
#ifdef AGENTOS_TRACE_ADJACENT
        uint64_t window = finished - pending_since;
        if (!window || window >= AOS_CHILD_PEER_HZ) {
            begin_numeric_row(AOS_CHILD_WINDOW_EXPIRED);
            decimal(generation);
            serial_log_putc(&log_channel, ' ');
            decimal(traced);
            serial_log_putc(&log_channel, ' ');
            decimal(samples[generation - 1][traced]);
            serial_log_putc(&log_channel, ' ');
            decimal(elapsed);
            serial_log_putc(&log_channel, ' ');
            decimal(window);
            serial_log_putc(&log_channel, '\n');
            fail("[child-spawn-parent] FAIL contiguous window deadline\n");
        }
        windows[generation - 1][traced] = (uint32_t)window;
#endif
#ifdef AGENTOS_TRACE_PAIRED
        if (traced) {
            uint64_t delay = finished - pending_since;
            if (delay >= AOS_CHILD_PEER_HZ) {
                /* The traced request runs first on odd generations. On
                 * even ones the plain batch separates it from its drain. */
                unsigned i = generation - 1;
                uint32_t control = generation & 1u ? samples[i][0] : batch_samples[i][0];
#ifdef AGENTOS_TRACE_SLICES
                if (!(generation & 1u)) report_slices(generation, 0);
                report_slices(generation, 1);
#endif
                begin_numeric_row(AOS_CHILD_CUTOFF_PREFIX);
                decimal(generation);
                serial_log_putc(&log_channel, ' ');
                decimal(wake - start);
                serial_log_putc(&log_channel, ' ');
                decimal(resumed - wake);
                serial_log_putc(&log_channel, ' ');
                decimal(yields);
                serial_log_putc(&log_channel, ' ');
                decimal(expired);
                serial_log_putc(&log_channel, '\n');
                begin_numeric_row(AOS_CHILD_EXPIRED_PREFIX);
                decimal(generation);
                serial_log_putc(&log_channel, ' ');
                decimal(samples[i][1]);
                serial_log_putc(&log_channel, ' ');
                decimal(control);
                serial_log_putc(&log_channel, ' ');
                decimal(elapsed);
                serial_log_putc(&log_channel, ' ');
                decimal(delay);
                serial_log_putc(&log_channel, '\n');
                fail("[child-spawn-parent] FAIL paired trace drain deadline\n");
            }
            drain_ticks[generation - 1] = (uint32_t)delay;
#ifdef AGENTOS_TRACE_SLICES
            /* Reuse the deadline probes after the timed interval ends. */
            signal_slices[generation - 1][0] = (uint32_t)(wake - start);
            signal_slices[generation - 1][1] = (uint32_t)(resumed - start);
#endif
        }
#endif
        if (!elapsed || elapsed >= AOS_CHILD_PEER_HZ) {
#ifdef AGENTOS_TRACE_SLICES
            report_slices(generation, traced);
#endif
            begin_numeric_row("batch overrun generation/traced/ticks ");
            decimal(generation);
            serial_log_putc(&log_channel, ' ');
            decimal(traced);
            serial_log_putc(&log_channel, ' ');
            decimal(elapsed);
            serial_log_putc(&log_channel, '\n');
            fail("[child-spawn-parent] FAIL batch deadline\n");
        }
        batch_samples[generation - 1][traced] = (uint32_t)elapsed;
    }
#ifdef AGENTOS_TRACE_EQUAL
    for (unsigned group = 0; group < 2; ++group) {
        for (unsigned j = 0; j < 2; ++j) {
            uint32_t duration = plain_control(generation, group ? AOS_CHILD_BATCH_SIZE : 1u, req);
            controls[group][generation - 1][(generation + j) & 1u] = duration;
        }
    }
#endif
    serial_log_wr32(req->data, 0, log_channel.slot);
}

#endif
#ifdef AGENTOS_SERIAL_RX_PRESSURE
static unsigned rejected_frames;
static unsigned tx_checkpoints;

static void malformed_status(unsigned words, uint64_t label, uint64_t op, uint64_t bytes)
{
    seL4_SetMR(0, op);
    seL4_SetMR(1, bytes);
    seL4_SetMR(2, log_channel.slot);
    for (unsigned i = 3; i < 9; ++i) seL4_SetMR(i, UINT64_MAX);
    seL4_MessageInfo_t info = seL4_Call(log_channel.ep,
        seL4_MessageInfo_new(label, 0, 0, words));
    uint64_t mr[8];
    for (unsigned i = 0; i < 8; ++i) mr[i] = seL4_GetMR(i);
    if (!serial_status_rejected(seL4_MessageInfo_get_label(info),
            seL4_MessageInfo_get_length(info), seL4_MessageInfo_get_extraCaps(info),
            seL4_MessageInfo_get_capsUnwrapped(info), mr)) {
        /* Report only the synthetic challenge. Never copy a malformed
         * reply or uninitialized IPC buffer bytes into the serial log. */
        begin_numeric_row("STATUS challenge index words label op bytes ");
        decimal(rejected_frames + 1u);
        serial_log_putc(&log_channel, ' ');
        decimal(words);
        serial_log_putc(&log_channel, ' ');
        decimal(label);
        serial_log_putc(&log_channel, ' ');
        decimal(op);
        serial_log_putc(&log_channel, ' ');
        decimal(bytes);
        serial_log_putc(&log_channel, '\n');
        fail("[child-spawn-parent] FAIL malformed STATUS reply residue\n");
    }
    ++rejected_frames;
}
#endif

static void peer_probe(uint64_t generation)
{
    sel4_msg_t req = {.opcode = MSG_SERIAL_STATUS, .length = sizeof(struct serial_req_status)};
    sel4_msg_t rep = {0};
    if (generation == 1u) {
        /* log_drain opens the first slot and keeps it through the run. */
        if (!serial_log_open(&log_channel) || log_channel.slot == 0u)
            fail("[child-spawn-parent] FAIL missing serial peer\n");
#ifdef AGENTOS_SERIAL_RX_TEST
        /* Slot zero is in the collector page, not this client page. */
        *(volatile uint64_t *)AGENTOS_SERIAL_SHMEM_VA = UINT64_C(0x9b5fd7a1e583c492);
#endif
        status_call(&req, &rep);
        if (rep.opcode != SEL4_ERR_BAD_ARG || rep.length != 4u ||
            serial_log_rd32(rep.data, 0) != SERIAL_ERR_BAD_SLOT)
            fail("[child-spawn-parent] FAIL foreign serial status\n");
        serial_log_wr32(req.data, 0, log_channel.slot);
        req.length = 0u;
        sel4_call(log_channel.ep, &req, &rep);
        if (rep.opcode != SEL4_ERR_BAD_ARG || rep.length)
            fail("[child-spawn-parent] FAIL malformed serial status\n");
        seL4_MessageInfo_t reply = seL4_Call(log_channel.ep,
            seL4_MessageInfo_new(MSG_SERIAL_STATUS, 0, 0, 0));
        if (seL4_MessageInfo_get_label(reply) != SEL4_ERR_BAD_ARG ||
            seL4_MessageInfo_get_length(reply) != _SEL4_MR_COUNT ||
            seL4_GetMR(1) != 0)
            fail("[child-spawn-parent] FAIL truncated serial request\n");
        req.length = sizeof(struct serial_req_status);
    }
    serial_log_wr32(req.data, 0, log_channel.slot);
    uint64_t hz;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(hz));
    if (hz != AOS_CHILD_PEER_HZ)
        fail("[child-spawn-parent] FAIL counter frequency\n");
    char event[] = "peer 000 status ok\n";
    event[5] += generation / 100;
    event[6] += generation / 10 % 10;
    event[7] += generation % 10;
    for (unsigned j = 0; j < 2; ++j) {
        unsigned trace = (generation + j) & 1u;
        uint64_t start = ticks();
        status_call(&req, &rep);
        uint64_t returned = ticks(), published = returned;
        if (rep.opcode != SEL4_ERR_OK ||
            rep.length != sizeof(struct serial_reply_status) ||
            serial_log_rd32(rep.data, 0) != SERIAL_OK ||
            serial_log_rd32(rep.data, 4) != 115200u)
            fail("[child-spawn-parent] FAIL serial progress\n");
        if (trace) {
#ifdef AGENTOS_TRACE_PAIRED
            /* The next traced batch is mandatory in this finite protocol.
             * Publish now and charge the shared wake and drain to that batch. */
            if (aos_log_ring_append((void *)AOS_LOG_CLIENT_VA, event, sizeof(event)-1u) != sizeof(event)-1u)
                fail("[child-spawn-parent] FAIL incomplete trace\n");
            pending_since = start;
#else
            if (aos_log_ring_write((void *)AOS_LOG_CLIENT_VA, event) != sizeof(event)-1u)
                fail("[child-spawn-parent] FAIL incomplete trace\n");
            published = ticks();
            seL4_Signal(AOS_LOG_NOTIFY_CAP);
#endif
        }
        uint64_t end = ticks(), elapsed = end - start;
#ifdef AGENTOS_TRACE_PAIRED
        published = end;
#endif
        if (!trace) published = end;
        struct peer_timing observation = { generation, returned - start,
            published - returned, end - published, elapsed };
        if (!elapsed || elapsed >= hz) {
            report_peer("peer-phases ", trace, &observation);
            begin_numeric_row("peer overrun generation/traced/ticks ");
            decimal(generation);
            serial_log_putc(&log_channel, ' ');
            decimal(trace);
            serial_log_putc(&log_channel, ' ');
            decimal(elapsed);
            serial_log_putc(&log_channel, '\n');
            fail("[child-spawn-parent] FAIL peer deadline\n");
        }
#ifdef AGENTOS_TRACE_PAIRED
        if (returned <= start || returned > end)
            fail("[child-spawn-parent] FAIL direct IPC clock\n");
        ipc_ticks[generation - 1][trace] = (uint32_t)(returned - start);
#else
        if (elapsed > slowest[trace].total)
            slowest[trace] = observation;
#endif
        samples[generation - 1][trace] = (uint32_t)elapsed;
#ifdef AGENTOS_TRACE_ADJACENT
        /* Charge validation, accounting and batch setup to the same
         * transaction. Restore the slot before the other direct call. */
        pending_since = start;
        batch_probe(generation, &req, j, 1);
#endif
    }
#if defined(AGENTOS_TRACE_BATCH) && !defined(AGENTOS_TRACE_ADJACENT)
    batch_probe(generation, &req, 0, 2);
#endif
#ifdef AGENTOS_SERIAL_RX_TEST
#ifdef AGENTOS_SERIAL_RX_PRESSURE
    /* Outside both timed arms. Keep the slot valid so authorization cannot
     * mask a decoder that narrows a high bit or accepts a wrong width. */
    const uint64_t op = MSG_SERIAL_STATUS, high = UINT64_C(1) << 32;
    for (unsigned words = 0; words <= 9; ++words)
        if (words != 8) malformed_status(words, op, op, 4);
    malformed_status(8, op, op | high, 4);
    malformed_status(8, op, op, 4 | high);
    malformed_status(8, MSG_SERIAL_READ, op, 4);
    malformed_status(8, op, op, 0);
#endif
    if (generation == 40 || generation == 90 || generation == 95 || generation == 99) {
#ifdef AGENTOS_SERIAL_RX_PRESSURE
        /* No READ before each checkpoint. Require IRQ delivery independently
         * of the serial service's fallback poll on READ. */
        const unsigned count = generation == 40 ? 20480 : generation == 90 ? 40960 :
                               generation == 95 ? 41600 : 41608;
        const unsigned wanted = generation == 99 ? 8 : SERIAL_RX_CAPACITY;
        const unsigned flags = SERIAL_ERR_RX_DROPPED;
#else
        const unsigned count = generation == 40 ? 8 : generation == 90 ? 16 :
                               generation == 95 ? 656 : 664;
        const unsigned wanted = generation == 95 ? SERIAL_RX_CAPACITY : 8;
        const unsigned flags = generation >= 95 ? SERIAL_ERR_RX_DROPPED : 0;
#endif
        serial_log_wr32(req.data, 0, log_channel.slot);
        status_call(&req, &rep);
        if (rep.opcode != SEL4_ERR_OK || rep.length != sizeof(struct serial_reply_status) ||
            serial_log_rd32(rep.data, 0) != SERIAL_OK ||
            serial_log_rd32(rep.data, 8) != count || serial_log_rd32(rep.data, 16) != flags)
        {
            begin_numeric_row("IRQ observed count flags ");
            decimal(serial_log_rd32(rep.data, 8));
            serial_log_putc(&log_channel, 32);
            decimal(serial_log_rd32(rep.data, 16));
            serial_log_putc(&log_channel, 10);
            fail("[child-spawn-parent] FAIL IRQ status\n");
        }
#ifdef AGENTOS_SERIAL_RX_PRESSURE
        /* Each checkpoint is between bursts. READ changes occupancy but
         * not cumulative RX. Only our own marker should advance TX. */
        uint32_t tx_before = serial_log_rd32(rep.data, 12);
        if (log_channel.used) fail("[child-spawn-parent] FAIL pending TX bytes\n");
#endif
        req.opcode = MSG_SERIAL_READ;
        req.length = 8;
        serial_log_wr32(req.data, 4, SERIAL_SHMEM_SLOT_STRIDE);
        sel4_call(log_channel.ep, &req, &rep);
        if (rep.opcode != SEL4_ERR_OK || rep.length != 8 ||
            serial_log_rd32(rep.data, 0) || serial_log_rd32(rep.data, 4) != wanted)
            fail("[child-spawn-parent] FAIL IRQ receipt\n");
        volatile uint8_t *page = (volatile uint8_t *)AGENTOS_SERIAL_SHMEM_VA +
                                  SERIAL_SHMEM_SLOT_OFFSET(log_channel.slot);
        for (unsigned k = 0; k < wanted; ++k) {
            uint8_t expected = generation == 95 ? (uint8_t)(k * 37u + 13u) :
                               (uint8_t)((generation == 40 ? 'a' : generation == 90 ? 'i' : 'q') + k);
#ifdef AGENTOS_SERIAL_RX_PRESSURE
            if (generation == 40 || generation == 90)
                expected = (uint8_t)((generation == 40 ? 10u : 50u) + k * 29u + (k >> 8));
#endif
            if (page[k] != expected)
                fail("[child-spawn-parent] FAIL IRQ payload\n");
        }
#ifdef AGENTOS_SERIAL_RX_PRESSURE
        /* The IRQ payload marker triggers the next input. Hold it until
         * both STATUS snapshots have observed this independent write. */
        char probe[] = "[child-spawn-parent] lab TX probe 1\n";
        probe[sizeof(probe) - 3] += tx_checkpoints;
        serial_log_puts(&log_channel, probe);
        uint32_t expected_tx = tx_before + (uint32_t)(sizeof(probe) - 1u);
        req = (sel4_msg_t){.opcode = MSG_SERIAL_STATUS, .length = sizeof(struct serial_req_status)};
        serial_log_wr32(req.data, 0, log_channel.slot);
        for (unsigned repeat = 0; repeat < 2; ++repeat) {
            status_call(&req, &rep);
            if (rep.opcode != SEL4_ERR_OK || rep.length != sizeof(struct serial_reply_status) ||
                serial_log_rd32(rep.data, 0) != SERIAL_OK ||
                serial_log_rd32(rep.data, 4) != 115200u ||
                serial_log_rd32(rep.data, 8) != count ||
                serial_log_rd32(rep.data, 12) != expected_tx ||
                serial_log_rd32(rep.data, 16) != flags)
                fail("[child-spawn-parent] FAIL stale serial checkpoint\n");
        }
        ++tx_checkpoints;
#endif
        serial_log_puts(&log_channel, generation == 40 ?
            "[child-spawn-parent] lab first IRQ payload OK\n" :
            generation == 90 ? "[child-spawn-parent] lab second IRQ payload OK\n" :
            generation == 95 ? "[child-spawn-parent] lab overflow IRQ payload OK\n" :
                               "[child-spawn-parent] lab recovery IRQ payload OK\n");
    }
#endif
    if (generation == AOS_CHILD_GENERATIONS) stalled_drain(&req);
}

#ifdef AGENTOS_NATIVE_TILE
#include "native_tile.h"
#endif

#if defined(AGENTOS_CHILD_REUSE_SC) || defined(AGENTOS_TILE_LINK)
#define BOUNDED_CHILD_WAIT
#endif

#ifdef AGENTOS_CHILD_REUSE_SC
static uint64_t reuse_start;
#ifdef AGENTOS_TILE_NET
static uint64_t tile_cpu_us;
#else
static uint64_t reuse_elapsed[AOS_CHILD_GENERATIONS];
static seL4_Time reuse_cpu[AOS_CHILD_GENERATIONS];
#endif
#ifdef AGENTOS_CHILD_STALL
static uint64_t timeout_ticks;
#endif
#endif

static void run_generation(uint64_t generation)
{
#ifdef AGENTOS_CHILD_REUSE_SC
    if (generation == 1) reuse_start = ticks();
    require_absent(AOS_CHILD_SPAWN_SELF_CNODE_SLOT, AOS_CHILD_SPAWN_SCHEDCONTROL_SLOT,
                   AOS_CHILD_SPAWN_PARENT_CNODE_BITS);
#endif
    aos_endow_ledger_init(&g_ledger);

    /* ── Step 1: retype the two objects this PD endows. Both are fresh,
     * so this PD holds them at full rights. ── */
    seL4_CPtr ntfn = AOS_CHILD_SPAWN_PARENT_NTFN_SLOT;
    if (seL4_Untyped_Retype(AOS_CHILD_SPAWN_POOL_SLOT, seL4_NotificationObject, 0u,
            AOS_CHILD_SPAWN_SELF_CNODE_SLOT, 0u, 0u, ntfn, 1u) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL prep1\n");
    }

    seL4_CPtr content_frame = AOS_CHILD_SPAWN_CONTENT_FRAME_SLOT;
    if (seL4_Untyped_Retype(AOS_CHILD_SPAWN_POOL_SLOT, seL4_ARM_SmallPageObject, 0u,
            AOS_CHILD_SPAWN_SELF_CNODE_SLOT, 0u, 0u, content_frame, 1u) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL prep2\n");
    }

    seL4_CPtr gift_frame = AOS_CHILD_SPAWN_GIFT_FRAME_SLOT;
    if (seL4_Untyped_Retype(AOS_CHILD_SPAWN_POOL_SLOT, seL4_ARM_SmallPageObject, 0u,
            AOS_CHILD_SPAWN_SELF_CNODE_SLOT, 0u, 0u, gift_frame, 1u) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL prep3\n");
    }

    /*
     * AOS_CHILD_SPAWN_PARENT_SCRATCH_VA is not part of any region root's
     * normal PD construction mapped (ELF image, stack, IPC buffer), so it
     * has no page table yet -- retype on seL4_FailedLookup via the SAME
     * aos_pt_scratch_t/aos_pt_map_retrying() child_spawn.c itself uses
     * internally (see child_spawn.h), rather than a second hand-rolled
     * copy of that retry loop, using dedicated scratch slots outside
     * aos_child_spawn()'s own range.
     */
    aos_pt_scratch_init(&g_pt_scratch, AOS_CHILD_SPAWN_POOL_SLOT,
                         AOS_CHILD_SPAWN_SELF_CNODE_SLOT, AOS_CHILD_SPAWN_PARENT_CNODE_BITS,
                         AOS_CHILD_SPAWN_PARENT_SCRATCH_PT_BASE, 4u);

    /* ── Step 2: copy the child's image into the fresh (zero-filled by
     * retype) content frame via a transient mapping into THIS PD's own
     * VSpace. The frame is unmapped again immediately: aos_child_spawn()
     * maps it a second time, into the CHILD's VSpace, and this PD never
     * touches it again. ── */
    if (scratch_map(content_frame) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL prep4\n");
    }
    seL4_Word blob_len = (seL4_Word)(__child_spawn_payload_end - __child_spawn_payload_start);
    if (blob_len > 4096u) {
        /* The child's image must fit in the one page aos_child_spawn()
         * maps for it. Growing tests/child-spawn/child_pd.c materially
         * risks exceeding this -- fail loudly rather than copy a
         * truncated image. */
        fail("[child-spawn-parent] FAIL prep5\n");
    }
    volatile uint8_t *dst = (volatile uint8_t *)AOS_CHILD_SPAWN_PARENT_SCRATCH_VA;
    for (seL4_Word i = 0; i < blob_len; i++) {
        dst[i] = __child_spawn_payload_start[i];
    }
    /* Bytes at [blob_len, 4096) stay zero from the fresh retype -- exactly
     * what the child's .bss, if any, needs, as long as the child's whole
     * image (code + rodata + data + bss) fits in one page.
     *
     * Publish these writes past THIS PD's own D-cache before unmapping
     * and handing the frame to aos_child_spawn(), which maps it into the
     * CHILD's VSpace: AArch64 requires explicit data-cache maintenance
     * here, exactly as kernel/agentos-root-task/src/pd_vspace.c's
     * sync_scratch_frame() documents and does for root's own identical
     * scratch-alias-then-remap pattern ("AArch64 requires explicit
     * data-cache maintenance ... x86-64 is cache coherent"). Without
     * this, the child's instruction fetch from this frame can observe
     * stale or uninitialised memory on real hardware even though the
     * writes above are complete from this PD's own point of view --
     * QEMU TCG has no cache model and will not catch a missing clean. */
    if (seL4_ARM_Page_CleanInvalidate_Data(content_frame, 0u, 4096u) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL prep6\n");
    }
    AGENTOS_MEMORY_FENCE();
    seL4_ARM_Page_Unmap(content_frame);

    /* Same treatment for the gift frame: write the Probe 1 pattern the
     * child will check for, publish it past this PD's D-cache, and unmap.
     * The child reads these exact 16 bytes and answers at
     * AOS_CHILD_SPAWN_RESP_OFF. */
    if (scratch_map(gift_frame) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL prep7\n");
    }
    volatile uint64_t *pattern = (volatile uint64_t *)AOS_CHILD_SPAWN_PARENT_SCRATCH_VA;
    for (unsigned i = 0; i < 4096u / sizeof(*pattern); i++)
        if (pattern[i]) fail("[child-spawn-parent] FAIL stale gift\n");
    pattern[0] = AOS_CHILD_SPAWN_PATTERN0;
    pattern[1] = AOS_CHILD_SPAWN_PATTERN1;
    pattern[2] = generation;
#ifdef AGENTOS_NATIVE_TILE
    if (generation) prepare_tile(generation);
#endif
    if (seL4_ARM_Page_CleanInvalidate_Data(gift_frame, 0u, 4096u) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL prep8\n");
    }
    AGENTOS_MEMORY_FENCE();
    seL4_ARM_Page_Unmap(gift_frame);

    /*
     * A frame capability records at most ONE mapping, and the child's
     * mapping has to persist while this PD maps the same object again to
     * read the response. So the capability that gets mapped into the
     * child's VSpace (and minted into its CNode) is a COPY; the original
     * at AOS_CHILD_SPAWN_GIFT_FRAME_SLOT stays unmapped and is what this
     * PD maps at the end. Both name the same object and seL4 treats them
     * identically -- this is a mechanical requirement, not a security
     * boundary.
     */
    if (seL4_CNode_Copy(AOS_CHILD_SPAWN_SELF_CNODE_SLOT, AOS_CHILD_SPAWN_GIFT_COPY_SLOT,
            AOS_CHILD_SPAWN_PARENT_CNODE_BITS, AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
            gift_frame, AOS_CHILD_SPAWN_PARENT_CNODE_BITS, seL4_AllRights) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL prep9\n");
    }

    /* ── Step 3 (PROBE 3): the doomed spawn. ────────────────────────────
     *
     * Two endowment entries. The first names the Notification this PD
     * really holds and WILL mint successfully. The second names
     * AOS_CHILD_SPAWN_ABSENT_SLOT, which is empty and always will be, but
     * the holdings declaration claims a capability is there -- so the pair
     * is internally consistent and aos_endowment_validate() accepts it.
     * The mint of entry 1 then fails inside the kernel, after entry 0 has
     * already landed in the child's CNode. That is precisely the state the
     * "no partially-endowed child ever runs" rule exists for.
     *
     * This also, deliberately, regression-tests aos_child_spawn()'s
     * caller-owned-frame unmap on failure. The doomed spawn below and the
     * real spawn further down pass the SAME content_frame capability.
     * seL4_ARM_Page_Map records the mapping ON THE FRAME CAPABILITY, so if
     * fail_teardown() ever stopped unmapping it, this frame would still
     * believe it is mapped into the VSpace the doomed spawn destroyed, and
     * the real spawn would fail at STEP_CONTENT_MAP -- Probe 1's marker
     * would vanish and make test-child-spawn would fail. Keep the two
     * spawns sharing one content_frame; it is load-bearing, not
     * incidental economy.
     */
    if (!generation) {
        aos_endowment_t doomed_holdings = {
            .version = AOS_ENDOWMENT_VERSION,
            .count = 2u,
            .caps = {
                { .kind = AOS_CHILD_SPAWN_KIND_NOTIFICATION, .rights = 0xFu,
                  .parent_slot = AOS_CHILD_SPAWN_PARENT_NTFN_SLOT },
                /* The lie. Nothing is in this slot. */
                { .kind = AOS_CHILD_SPAWN_KIND_NOTIFICATION, .rights = 0xFu,
                  .parent_slot = AOS_CHILD_SPAWN_ABSENT_SLOT },
            },
        };
        aos_endowment_t doomed_endow = {
            .version = AOS_ENDOWMENT_VERSION,
            .count = 2u,
            .caps = {
                { .kind = AOS_CHILD_SPAWN_KIND_NOTIFICATION, .rights = 0x1u,
                  .parent_slot = AOS_CHILD_SPAWN_PARENT_NTFN_SLOT },
                { .kind = AOS_CHILD_SPAWN_KIND_NOTIFICATION, .rights = 0x1u,
                  .parent_slot = AOS_CHILD_SPAWN_ABSENT_SLOT },
            },
        };
        seL4_CPtr doomed_cptrs[2] = {
            AOS_CHILD_SPAWN_PARENT_NTFN_SLOT,
            AOS_CHILD_SPAWN_ABSENT_SLOT,
        };
        aos_child_spawn_req_t doomed = {
            .pool_ut            = AOS_CHILD_SPAWN_POOL_SLOT,
            .self_cnode         = AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
            .self_cnode_bits    = AOS_CHILD_SPAWN_PARENT_CNODE_BITS,
            .self_tcb           = AOS_CHILD_SPAWN_SELF_TCB_SLOT,
            .asid_pool          = AOS_CHILD_SPAWN_ASID_POOL_SLOT,
#ifdef CONFIG_KERNEL_MCS
#ifdef AGENTOS_CHILD_REUSE_SC
            .retained_sc        = AOS_CHILD_REUSE_SC_SLOT,
#else
            .sched_control      = AOS_CHILD_SPAWN_SCHEDCONTROL_SLOT,
#endif
#endif
            .scratch_slot       = AOS_CHILD_SPAWN_SCRATCH_BASE,
            .scratch_count      = AOS_CHILD_SPAWN_SCRATCH_COUNT,
            .content_frame      = content_frame,
            .content_va         = AOS_CHILD_SPAWN_CONTENT_VA,
            .extra_maps         = NULL,
            .extra_map_count    = 0u,
            /* No fault handler: this spawn is expected to fail at the
             * endowment step and its TCB is never resumed, so there is
             * nothing to report. Asking root to install one would also
             * burn the single-shot installer request below. */
            .fault_ep           = seL4_CapNull,
            .fault_install_ep   = seL4_CapNull,
            .entry_point        = AOS_CHILD_SPAWN_ENTRY_VA,
            .stack_va_top       = AOS_CHILD_SPAWN_STACK_VA_TOP,
            .ipc_buf_va         = AOS_CHILD_SPAWN_IPC_BUF_VA,
            .arg0               = AOS_CHILD_SPAWN_CHILD_NTFN_SLOT,
            .arg1               = AOS_CHILD_SPAWN_CHILD_FRAME_SLOT,
            .cnode_size_bits    = AOS_CHILD_SPAWN_CHILD_CNODE_BITS,
            .priority           = AOS_CHILD_SPAWN_CHILD_PRIORITY,
            .endow              = &doomed_endow,
            .parent_holdings    = &doomed_holdings,
            .endow_cptrs        = doomed_cptrs,
            .endow_child_base_slot = AOS_CHILD_SPAWN_CHILD_NTFN_SLOT,
            .endow_badge        = AOS_CHILD_SPAWN_BADGE,
            .ledger             = &g_ledger,
            .child_index        = 99u,
            .child_name         = "doomed_child",
        };

        aos_child_spawn_result_t doomed_result;
        int rc = aos_child_spawn(&doomed, &doomed_result);
        if (rc != AOS_CHILD_SPAWN_ERR_ENDOW) {
            /* Either it succeeded (catastrophic: a child ran with an
             * endowment the kernel should have refused) or it failed
             * somewhere else (the probe is testing the wrong thing). */
            serial_log_puts(&log_channel, "[child-spawn-parent] FAIL probe3-rc\n");
            report_spawn_failure(&doomed_result);
            park();
        }
        if (doomed_result.failed_endow_index != 1u) {
            fail("[child-spawn-parent] FAIL probe3-index\n");
        }
        /* Nothing left staged: every object the call retyped was deleted,
         * including the child's CNode and therefore the entry-0 mint that
         * HAD succeeded. */
        if (doomed_result.scratch_next != doomed_result.scratch_base ||
            doomed_result.tcb != seL4_CapNull) {
            fail("[child-spawn-parent] FAIL probe3-teardown\n");
        }
        /* Nothing ran: no signal can have arrived, because the only thread
         * that could have sent one was never resumed. seL4_Poll returns
         * immediately; a non-zero badge here would mean a child the spawn
         * reported as failed had nonetheless executed. */
        seL4_Word stray = 0u;
        (void)seL4_Poll(ntfn, &stray);
        if (stray != 0u) {
            fail("[child-spawn-parent] FAIL probe3-signalled\n");
        }
        /* Nothing reported: the ledger must not describe a child that does
         * not exist, even though one of its two mints succeeded. */
        if (g_ledger.count != 0u || g_ledger.dropped != 0u) {
            fail("[child-spawn-parent] FAIL probe3-ledger\n");
        }
        serial_log_puts(&log_channel, AOS_CHILD_SPAWN_MARKER_ENDOW_FAIL);
    }

    /* ── Step 4 (PROBES 1/2/4): the real spawn. ─────────────────────────
     *
     * `holdings` is this PD's own assertion, not independently measured
     * (see child_spawn.h's doc comment on
     * aos_child_spawn_req_t.parent_holdings) -- it happens to be true here
     * because both objects really were just freshly retyped with full
     * rights, but the real guarantee that `endow` cannot exceed it comes
     * from seL4_CNode_Mint's own rights-masking against the real source
     * capability at mint time, not from this struct.
     */
    aos_endowment_t holdings = {
        .version = AOS_ENDOWMENT_VERSION,
        .count = 2u,
        .caps = {
            { .kind = AOS_CHILD_SPAWN_KIND_NOTIFICATION,
              .rights = 0xFu, /* full rights: a freshly retyped object */
              .parent_slot = AOS_CHILD_SPAWN_PARENT_NTFN_SLOT },
            { .kind = AOS_CHILD_SPAWN_KIND_FRAME,
              .rights = 0xFu, /* full rights: a freshly retyped frame */
              .parent_slot = AOS_CHILD_SPAWN_GIFT_COPY_SLOT },
        },
    };
    aos_endowment_t endow = {
        .version = AOS_ENDOWMENT_VERSION,
        .count = 2u,
        .caps = {
            { .kind = AOS_CHILD_SPAWN_KIND_NOTIFICATION,
              .rights = 0x1u, /* write/Signal only -- NOT read/Wait, so the
                                * child can tell the parent something but
                                * can never itself wait for a signal back
                                * on this same object. A strict subset of
                                * the 0xF the parent declared it holds. */
              .parent_slot = AOS_CHILD_SPAWN_PARENT_NTFN_SLOT },
            { .kind = AOS_CHILD_SPAWN_KIND_FRAME,
              .rights = 0x3u, /* read+write, NOT grant: the child may use
                                * the frame and may not pass the capability
                                * on. Again a strict subset of 0xF. */
              .parent_slot = AOS_CHILD_SPAWN_GIFT_COPY_SLOT },
        },
    };
    seL4_CPtr endow_cptrs[2] = {
        AOS_CHILD_SPAWN_PARENT_NTFN_SLOT,
        AOS_CHILD_SPAWN_GIFT_COPY_SLOT,
    };
    /* The gift frame is mapped into the child's VSpace INSIDE
     * aos_child_spawn(), before the child is startable -- endowed memory
     * is part of the endowment, so it falls inside the same "no
     * partially-endowed child ever runs" window as the mints. */
    const aos_child_spawn_map_t extra_maps[1] = {
        { .frame = AOS_CHILD_SPAWN_GIFT_COPY_SLOT, .va = AOS_CHILD_SPAWN_GIFT_VA },
    };

    aos_child_spawn_req_t req = {
        .pool_ut            = AOS_CHILD_SPAWN_POOL_SLOT,
        .self_cnode         = AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
        .self_cnode_bits    = AOS_CHILD_SPAWN_PARENT_CNODE_BITS,
        .self_tcb           = AOS_CHILD_SPAWN_SELF_TCB_SLOT,
        .asid_pool          = AOS_CHILD_SPAWN_ASID_POOL_SLOT,
#ifdef CONFIG_KERNEL_MCS
#ifdef AGENTOS_CHILD_REUSE_SC
        .retained_sc        = AOS_CHILD_REUSE_SC_SLOT,
#else
        .sched_control      = AOS_CHILD_SPAWN_SCHEDCONTROL_SLOT,
#endif
#endif
        .scratch_slot       = AOS_CHILD_SPAWN_SCRATCH_BASE,
        .scratch_count      = AOS_CHILD_SPAWN_SCRATCH_COUNT,
        .content_frame      = content_frame,
        .content_va         = AOS_CHILD_SPAWN_CONTENT_VA,
        .extra_maps         = extra_maps,
        .extra_map_count    = 1u,
        /* This PD holds NO capability to root's fault endpoint. Instead it
         * calls root's installer endpoint, handing over the child's TCB,
         * and root installs its own badged fault-handler capability on
         * that TCB from root's own CSpace. Without it the child's Probe 2
         * fault would be invisible; with it, the Probe 2 marker cannot be
         * produced by any message this PD is able to send. */
        .fault_ep            = seL4_CapNull,
        .fault_install_ep    = generation ? seL4_CapNull : AOS_CHILD_SPAWN_INSTALL_EP_SLOT,
        .fault_install_label = AOS_CHILD_SPAWN_INSTALL_LABEL,
        .entry_point        = AOS_CHILD_SPAWN_ENTRY_VA,
        .stack_va_top       = AOS_CHILD_SPAWN_STACK_VA_TOP,
        .ipc_buf_va         = AOS_CHILD_SPAWN_IPC_BUF_VA,
        .arg0               = AOS_CHILD_SPAWN_CHILD_NTFN_SLOT,
        .arg1               = AOS_CHILD_SPAWN_CHILD_FRAME_SLOT,
        .cnode_size_bits    = AOS_CHILD_SPAWN_CHILD_CNODE_BITS,
        .priority           = AOS_CHILD_SPAWN_CHILD_PRIORITY,
        .endow              = &endow,
        .parent_holdings    = &holdings,
        .endow_cptrs        = endow_cptrs,
        .endow_child_base_slot = AOS_CHILD_SPAWN_CHILD_NTFN_SLOT,
        .endow_badge        = AOS_CHILD_SPAWN_BADGE,
        .ledger             = &g_ledger,
        .child_index        = AOS_CHILD_SPAWN_CHILD_INDEX,
        .child_name         = AOS_CHILD_SPAWN_CHILD_NAME,
    };

    aos_child_spawn_result_t result;
    if (aos_child_spawn(&req, &result) != AOS_CHILD_SPAWN_OK) {
        serial_log_puts(&log_channel, AOS_CHILD_SPAWN_MARKER_FAIL_SPAWN);
        report_spawn_failure(&result);
        park();
    }

    /* The child is now running (its TCB was resumed inside
     * aos_child_spawn only after every endowment succeeded). Wait for it
     * to use the Signal-only derivative it was given. */
    if (generation) {
#ifdef AGENTOS_TRACE_FIXED_PRESSURE
        /* Pin the measured footprint. A change in either direction must
         * fail before timing the serial service. The failed call uses an
         * empty slot so a slot collision cannot satisfy this check. */
        if (seL4_Untyped_Retype(AOS_CHILD_SPAWN_POOL_SLOT, seL4_UntypedObject,
                AOS_CHILD_CHUNK_BITS, AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
                0u, 0u, AOS_CHILD_PRESSURE_BASE, AOS_CHILD_PAIRED_CHUNKS) != seL4_NoError)
            fail("[child-spawn-parent] FAIL pressure group\n");
        if (seL4_Untyped_Retype(AOS_CHILD_SPAWN_POOL_SLOT, seL4_UntypedObject,
                AOS_CHILD_CHUNK_BITS, AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
                0u, 0u, AOS_CHILD_PRESSURE_BASE + AOS_CHILD_PAIRED_CHUNKS,
                1u) != seL4_NotEnoughMemory)
            fail("[child-spawn-parent] FAIL pressure remainder\n");
#else
        for (unsigned i = 0; i <= AOS_CHILD_CHUNKS; ++i) {
            seL4_Error err = seL4_Untyped_Retype(AOS_CHILD_SPAWN_POOL_SLOT,
                seL4_UntypedObject, AOS_CHILD_CHUNK_BITS, AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
                0u, 0u, AOS_CHILD_PRESSURE_BASE + i, 1u);
            if (i && err == seL4_NotEnoughMemory) break;
            if (err != seL4_NoError || i == AOS_CHILD_CHUNKS)
                fail("[child-spawn-parent] FAIL pool pressure\n");
        }
#endif
#ifndef AGENTOS_TILE_LINK
        peer_probe(generation);
#endif
    } else {
        serial_log_puts(&log_channel, "[child-spawn-parent] spawned ok, waiting\n");
    }
    seL4_Word badge = 0u;
#ifdef BOUNDED_CHILD_WAIT
    uint64_t wait_start = ticks();
    int expired = 0;
    if (generation) {
        for (;;) {
            (void)seL4_Poll(ntfn, &badge);
            expired = ticks() - wait_start >= 2u * AOS_CHILD_PEER_HZ;
            if (badge || expired) break;
            seL4_Yield();
        }
        if (expired && seL4_TCB_Suspend(result.tcb) != seL4_NoError)
            fail("[child-spawn-parent] FAIL timeout suspend\n");
    } else
#endif
    seL4_Wait(ntfn, &badge);
#ifdef AGENTOS_CHILD_STALL
    if (generation == 50u && !expired)
        fail("[child-spawn-parent] FAIL missing child stall\n");
#endif
#ifdef BOUNDED_CHILD_WAIT
    if (!expired && badge != AOS_CHILD_SPAWN_BADGE) {
#else
    if (badge != AOS_CHILD_SPAWN_BADGE) {
#endif
        fail("[child-spawn-parent] FAIL probe1-badge\n");
    }
    /* A signal is no memory ownership barrier against a hostile writer.
     * Withdraw the mapping using the cap used to create it. This child
     * has no VSpace cap and cannot establish an alias. */
    if (seL4_ARM_Page_Unmap(AOS_CHILD_SPAWN_GIFT_COPY_SLOT) != seL4_NoError ||
        seL4_CNode_Delete(result.cnode, AOS_CHILD_SPAWN_CHILD_FRAME_SLOT,
                          AOS_CHILD_SPAWN_CHILD_CNODE_BITS) != seL4_NoError)
        fail("[child-spawn-parent] FAIL response handoff\n");
    require_absent(result.cnode, AOS_CHILD_SPAWN_CHILD_FRAME_SLOT,
                   AOS_CHILD_SPAWN_CHILD_CNODE_BITS);

    /* ── PROBE 1: verify what the child actually did. ───────────────────
     *
     * Map this PD's OWN (still unmapped) capability to the gift frame and
     * read the child's response. seL4_ARM_Page_Invalidate_Data discards
     * any stale lines this PD might hold for the page before the read --
     * this PD cleaned its own writes out before unmapping, so nothing is
     * lost; QEMU TCG models no cache, so this matters on real hardware
     * only, which is exactly when it would matter most.
     */
    if (scratch_map(gift_frame) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL probe1-map\n");
    }
    if (seL4_ARM_Page_Invalidate_Data(gift_frame, 0u, 4096u) != seL4_NoError) {
        fail("[child-spawn-parent] FAIL probe1-inval\n");
    }
    AGENTOS_MEMORY_FENCE();

    seL4_ARM_Page_GetAddress_t parent_pa = seL4_ARM_Page_GetAddress(gift_frame);
    if (parent_pa.error != seL4_NoError) {
        fail("[child-spawn-parent] FAIL probe1-paddr\n");
    }
    volatile const uint64_t *resp = (volatile const uint64_t *)
        (AOS_CHILD_SPAWN_PARENT_SCRATCH_VA + AOS_CHILD_SPAWN_RESP_OFF);
    const char *response_error = 0;
#ifdef BOUNDED_CHILD_WAIT
    if (expired) {
#ifdef AGENTOS_TILE_LINK
        tile.failure = "[child-spawn-parent] FAIL tile timeout\n";
#endif
#ifdef AGENTOS_CHILD_STALL
        /* Inspect only the fault witness after withdrawing write access. */
        if (generation == 50u && (badge || resp[0] != ~((uint64_t)AOS_CHILD_SPAWN_RESP_MAGIC)))
            fail("[child-spawn-parent] FAIL missing poison\n");
#endif
        goto teardown;
    }
#endif
    /* Validate the envelope before accepting any tile. Compare the
     * child's reported address with our own cap to the same frame.
     * A bad response is child-controlled. Parking here would bypass
     * pool revocation and strand the caller until gateway expiry. */
    if (resp[0] != AOS_CHILD_SPAWN_RESP_MAGIC)
        response_error = "[child-spawn-parent] FAIL probe1-magic\n";
    else if (resp[1] != (uint64_t)parent_pa.paddr)
        response_error = "[child-spawn-parent] FAIL probe1-paddr-mismatch\n";
    else if (resp[2] != ~(uint64_t)AOS_CHILD_SPAWN_PATTERN0 ||
             resp[3] != ~(uint64_t)AOS_CHILD_SPAWN_PATTERN1)
        response_error = "[child-spawn-parent] FAIL probe1-pattern\n";
    else if (resp[4] != ~generation)
        response_error = "[child-spawn-parent] FAIL generation\n";
#ifdef AGENTOS_NATIVE_TILE
    if (generation) tile.failure = response_error ? response_error : accept_tile(generation);
#endif
#ifdef BOUNDED_CHILD_WAIT
teardown:
#endif
    if (generation) {
        require_absent(result.cnode, PD_CNODE_SLOT_NAMESERVER_EP, AOS_CHILD_SPAWN_CHILD_CNODE_BITS);
        require_absent(result.cnode, PD_CNODE_SLOT_SERIAL_EP, AOS_CHILD_SPAWN_CHILD_CNODE_BITS);
#ifdef BOUNDED_CHILD_WAIT
        if ((!expired && seL4_TCB_Suspend(result.tcb) != seL4_NoError) ||
#else
        if (seL4_TCB_Suspend(result.tcb) != seL4_NoError ||
#endif
#ifdef AGENTOS_CHILD_REUSE_SC
            seL4_SchedContext_UnbindObject(AOS_CHILD_REUSE_SC_SLOT, result.tcb) != seL4_NoError ||
            seL4_SchedContext_UnbindObject(AOS_CHILD_REUSE_SC_SLOT, result.tcb) != seL4_IllegalOperation ||
#endif
            seL4_ARM_Page_Unmap(gift_frame) != seL4_NoError ||
            seL4_CNode_Revoke(AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
                AOS_CHILD_SPAWN_POOL_SLOT, AOS_CHILD_SPAWN_PARENT_CNODE_BITS) != seL4_NoError)
            fail("[child-spawn-parent] FAIL pool teardown\n");
        require_absent(AOS_CHILD_SPAWN_SELF_CNODE_SLOT, result.tcb, AOS_CHILD_SPAWN_PARENT_CNODE_BITS);
#ifdef AGENTOS_CHILD_REUSE_SC
        /* Read after revoke. Consumed clears accounting, not the refill queue. */
        seL4_SchedContext_Consumed_t used = seL4_SchedContext_Consumed(AOS_CHILD_REUSE_SC_SLOT);
        seL4_SchedContext_Consumed_t reset = seL4_SchedContext_Consumed(AOS_CHILD_REUSE_SC_SLOT);
        if (used.error || reset.error || reset.consumed)
            fail("[child-spawn-parent] FAIL retained context accounting\n");
#ifdef AGENTOS_TILE_NET
        /* All probe and tile children share one initial burst. Check
         * accumulated CPU before returning even a successful tile. */
        uint64_t elapsed = ticks() - reuse_start;
        _Static_assert(AOS_CHILD_PEER_HZ == 62500000u &&
                       AOS_CHILD_REUSE_PERIOD_US == 1000000u &&
                       AOS_CHILD_REUSE_BUDGET_US == 10000u, "update tile accounting");
        uint64_t limit = AOS_CHILD_REUSE_BUDGET_US + elapsed / 6250u;
        if (tile_cpu_us > limit || used.consumed > limit - tile_cpu_us)
            tile.failure = "[child-spawn-parent] FAIL tile CPU allowance\n";
        else
            tile_cpu_us += used.consumed;
        begin_numeric_row("tile-sc ");
        decimal(generation);
        serial_log_putc(&log_channel, ' ');
        decimal(used.consumed);
        serial_log_putc(&log_channel, ' ');
        decimal(elapsed);
        serial_log_putc(&log_channel, '\n');
#else
        reuse_cpu[generation - 1] = used.consumed;
        reuse_elapsed[generation - 1] = ticks() - reuse_start;
#endif
#endif
        require_absent(AOS_CHILD_SPAWN_SELF_CNODE_SLOT, gift_frame, AOS_CHILD_SPAWN_PARENT_CNODE_BITS);
        require_absent(AOS_CHILD_SPAWN_SELF_CNODE_SLOT, ntfn, AOS_CHILD_SPAWN_PARENT_CNODE_BITS);
        require_absent(AOS_CHILD_SPAWN_SELF_CNODE_SLOT, AOS_CHILD_PRESSURE_BASE,
                       AOS_CHILD_SPAWN_PARENT_CNODE_BITS);
#ifdef AGENTOS_TRACE_FIXED_PRESSURE
        require_absent(AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
                       AOS_CHILD_PRESSURE_BASE + AOS_CHILD_PAIRED_CHUNKS - 1u,
                       AOS_CHILD_SPAWN_PARENT_CNODE_BITS);
#endif
#ifdef AGENTOS_NATIVE_TILE
        /* Only a linked request has a caller to notify after teardown. */
#ifdef AGENTOS_TILE_LINK
        if (expired) {
            begin_numeric_row("CM5_TIMEOUT_REAPED ");
            decimal(ticks() - wait_start);
            serial_log_putc(&log_channel, '\n');
        }
        if (generation > AOS_TILE_PROBES) return;
#endif
        if (tile.failure) fail(tile.failure);
#else
        if (response_error) fail(response_error);
#endif
#ifdef AGENTOS_CHILD_REUSE_SC
        if (expired) {
#ifdef AGENTOS_CHILD_STALL
            if (generation == 50u) {
                timeout_ticks = ticks() - wait_start;
                reuse_elapsed[generation - 1] = ticks() - reuse_start;
                return;
            }
#endif
            fail("[child-spawn-parent] FAIL child completion timeout\n");
        }
#endif
        return;
    }
    /* The final fault probe deliberately keeps its child alive. */
    if (response_error) fail(response_error);
    serial_log_puts(&log_channel, AOS_CHILD_SPAWN_HANDOFF);
    serial_log_puts(&log_channel, AOS_CHILD_SPAWN_MARKER_OK);

    /* ── PROBE 4: the endowment-delta ledger. ───────────────────────────
     *
     * aos_child_spawn() appended one entry per successful mint and rolled
     * back the doomed spawn's entries in full. Fold them into a T4
     * authority snapshot and print it with T4's own formatter: the
     * delegating domain reporting its runtime delegation is exactly the
     * gap platform/authority.h names ("runtime delegation must be
     * separately reported by the delegating domain"), so this goes
     * through that path rather than inventing a second one.
     *
     * This is a REPORT, NOT A PROOF. seL4 exposes no capability-
     * enumeration syscall, so nothing here verifies that the child holds
     * what this says it holds, or that it holds nothing else. The
     * subsetting invariant is enforced by the kernel, unconditionally and
     * independently of this record: seL4_CNode_Mint masks requested rights
     * against the real source capability, and a domain cannot mint from a
     * capability it does not possess.
     */
    aos_authority_init(&g_snapshot);
    if (aos_endow_ledger_merge(&g_ledger, &g_snapshot) != AOS_ENDOW_LEDGER_OK) {
        fail("[child-spawn-parent] FAIL probe4-merge\n");
    }
    if (g_snapshot.pd_count != 1u ||
        g_snapshot.pds[0].pd_index != AOS_CHILD_SPAWN_CHILD_INDEX ||
        g_snapshot.pds[0].counts[AOS_AUTHORITY_KIND_NOTIFICATION] != 1u ||
        g_snapshot.pds[0].counts[AOS_AUTHORITY_KIND_FRAME] != 1u ||
        g_snapshot.total_recorded != 2u ||
        g_snapshot.truncated_adds != 0u ||
        g_snapshot.saturated != 0u) {
        fail("[child-spawn-parent] FAIL probe4-counts\n");
    }
    if (aos_authority_format(&g_snapshot, g_report, sizeof(g_report)) <= 0) {
        fail("[child-spawn-parent] FAIL probe4-format\n");
    }
    serial_log_puts(&log_channel, AOS_CHILD_SPAWN_MARKER_LEDGER_BEGIN);
    serial_log_puts(&log_channel, g_report);
    serial_log_puts(&log_channel, AOS_CHILD_SPAWN_MARKER_LEDGER_OK);
}

void pd_main(seL4_CPtr endpoint, seL4_CPtr nameserver)
{
    (void)endpoint;
    (void)nameserver;
#ifdef AGENTOS_TRACE_BATCH
    /* Startup messages from the other PDs can still be queued. Establish
     * a working collector before starting the first pressure generation. */
    aos_log_ring_t *ring = (void *)AOS_LOG_CLIENT_VA;
    if (aos_log_ring_write(ring, AOS_CHILD_COLLECTOR_READY) != sizeof(AOS_CHILD_COLLECTOR_READY)-1u)
        fail("[child-spawn-parent] FAIL collector startup append\n");
    seL4_Signal(AOS_LOG_NOTIFY_CAP);
    uint64_t start = ticks();
    while (__atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE) != ring->head) {
        if (ticks() - start >= 30u * AOS_CHILD_PEER_HZ)
            fail("[child-spawn-parent] FAIL collector startup deadline\n");
        seL4_Yield();
    }
#endif
#ifdef AGENTOS_TILE_LINK
    serve_tiles();
#if defined(AGENTOS_TILE_NET) && defined(AGENTOS_NATIVE_NET_ISOLATION_PROBE)
    extern void agentos_pd_net_isolation_probe(void);
    agentos_pd_net_isolation_probe();
    fail("[child-spawn-parent] FAIL forbidden network access returned\n");
#endif
    park();
#elif defined(AGENTOS_NATIVE_TILE)
    native_workload();
#else
    for (unsigned i = 1; i <= AOS_CHILD_GENERATIONS; i++) run_generation(i);
#endif
#ifdef AGENTOS_SERIAL_RX_TEST
    if (*(volatile uint64_t *)AGENTOS_SERIAL_SHMEM_VA != UINT64_C(0x9b5fd7a1e583c492))
        fail("[child-spawn-parent] FAIL serial transfer page alias\n");
    serial_log_puts(&log_channel, "[child-spawn-parent] lab private serial page intact\n");
#ifdef AGENTOS_SERIAL_RX_PRESSURE
    if (rejected_frames != 1300u)
        fail("[child-spawn-parent] FAIL malformed STATUS coverage\n");
    if (tx_checkpoints != 4u)
        fail("[child-spawn-parent] FAIL TX checkpoint coverage\n");
    serial_log_puts(&log_channel, "[child-spawn-parent] lab RX pressure 41608 bytes 1300 rejections 4 TX checkpoints verified\n");
#endif
#endif
#ifdef AGENTOS_TRACE_PAIRED
    rank_direct_calls();
#ifdef AGENTOS_TRACE_SLICES
    serial_log_puts(&log_channel, AOS_CHILD_SLICES_MARKER);
#endif
#endif
    report_peer("peer-phases ", 0, &slowest[0]);
#if defined(AGENTOS_CHILD_REUSE_SC) && !defined(AGENTOS_TILE_NET)
    serial_log_puts(&log_channel, "[child-spawn-parent] lab retained context v1\n");
#ifdef AGENTOS_CHILD_STALL
    begin_numeric_row("retained-timeout 50 ");
    decimal(timeout_ticks);
    serial_log_putc(&log_channel, '\n');
#endif
    for (unsigned i = 0; i < AOS_CHILD_GENERATIONS; ++i) {
        begin_numeric_row("retained-sc ");
        decimal(i + 1u);
        serial_log_putc(&log_channel, ' ');
        decimal(reuse_cpu[i]);
        serial_log_putc(&log_channel, ' ');
        decimal(reuse_elapsed[i]);
        serial_log_putc(&log_channel, '\n');
    }
#endif
    report_peer("peer-phases ", 1, &slowest[1]);
#ifdef AGENTOS_TRACE_PAIRED
    report_peer(AOS_CHILD_P99_PREFIX, 0, &second[0]);
    report_peer(AOS_CHILD_P99_PREFIX, 1, &second[1]);
#endif
    for (unsigned i = 0; i < AOS_CHILD_GENERATIONS; i++) {
        begin_numeric_row(AOS_CHILD_PAIR_PREFIX);
        decimal(i + 1u);
        serial_log_putc(&log_channel, ' ');
        decimal(samples[i][0]);
        serial_log_putc(&log_channel, ' ');
        decimal(samples[i][1]);
        serial_log_putc(&log_channel, '\n');
#ifdef AGENTOS_TRACE_PAIRED
        begin_numeric_row(AOS_CHILD_IPC_PREFIX);
        decimal(i + 1u);
        serial_log_putc(&log_channel, ' ');
        decimal(ipc_ticks[i][0]);
        serial_log_putc(&log_channel, ' ');
        decimal(ipc_ticks[i][1]);
        serial_log_putc(&log_channel, '\n');
#endif
#ifdef AGENTOS_TRACE_BATCH
        begin_numeric_row(AOS_CHILD_BATCH_PREFIX);
        decimal(i + 1u);
        serial_log_putc(&log_channel, ' ');
        decimal(batch_samples[i][0]);
        serial_log_putc(&log_channel, ' ');
        decimal(batch_samples[i][1]);
        serial_log_putc(&log_channel, '\n');
#ifdef AGENTOS_TRACE_SLICES
        report_slices(i + 1u, 0);
        report_slices(i + 1u, 1);
        begin_numeric_row(AOS_CHILD_SIGNAL_SLICES);
        decimal(i + 1u);
        for (unsigned k = 0; k < 2; ++k) {
            serial_log_putc(&log_channel, ' ');
            decimal(signal_slices[i][k]);
        }
        serial_log_putc(&log_channel, '\n');
        for (unsigned mode = 0; mode < 2; ++mode) {
            begin_numeric_row(AOS_CHILD_CALL_SLICES);
            decimal(i + 1u);
            serial_log_putc(&log_channel, ' ');
            decimal(mode);
            for (unsigned deny = 0; deny < 2; ++deny) {
                const struct status_spans *s = &spans[i][mode][deny];
                serial_log_putc(&log_channel, ' ');
                decimal(s->total);
                serial_log_putc(&log_channel, ' ');
                decimal(s->maximum);
                serial_log_putc(&log_channel, ' ');
                decimal(s->slow);
            }
            serial_log_putc(&log_channel, '\n');
        }
#endif
#ifdef AGENTOS_TRACE_PAIRED
#ifdef AGENTOS_TRACE_EARLY
        begin_numeric_row("early-wake ");
        decimal(i + 1u);
        serial_log_putc(&log_channel, ' ');
        decimal(early[i].at);
        serial_log_putc(&log_channel, ' ');
        decimal(early[i].age);
        serial_log_putc(&log_channel, ' ');
        decimal(early[i].resumed);
        serial_log_putc(&log_channel, ' ');
        decimal(early[i].consumed);
        serial_log_putc(&log_channel, '\n');
#endif
        begin_numeric_row(AOS_CHILD_DRAIN_PREFIX);
        decimal(i + 1u);
        serial_log_putc(&log_channel, ' ');
        decimal(drain_ticks[i]);
        serial_log_putc(&log_channel, '\n');
#ifdef AGENTOS_TRACE_EQUAL
        for (unsigned group = 0; group < 2; ++group) {
            begin_numeric_row(group ? AOS_CHILD_CONTROL_BATCH : AOS_CHILD_CONTROL_PEER);
            decimal(i + 1);
            serial_log_putc(&log_channel, ' ');
            decimal(controls[group][i][0]);
            serial_log_putc(&log_channel, ' ');
            decimal(controls[group][i][1]);
            serial_log_putc(&log_channel, '\n');
        }
#endif
#ifdef AGENTOS_TRACE_ADJACENT
        begin_numeric_row(AOS_CHILD_WINDOW_PREFIX);
        decimal(i + 1u);
        serial_log_putc(&log_channel, ' ');
        decimal(windows[i][0]);
        serial_log_putc(&log_channel, ' ');
        decimal(windows[i][1]);
        serial_log_putc(&log_channel, '\n');
#endif
#endif
#endif
    }
#ifdef AGENTOS_TRACE_BATCH
#ifdef AGENTOS_TRACE_EARLY
    serial_log_puts(&log_channel, "[child-spawn-parent] lab early notification v1\n");
#endif
#ifdef AGENTOS_TRACE_EQUAL
    serial_log_puts(&log_channel, AOS_CHILD_CONTROL_MARKER);
#endif
#ifdef AGENTOS_TRACE_FIXED_PRESSURE
    serial_log_puts(&log_channel, "[child-spawn-parent] PL011 idle slot verified v1\n");
#endif
    serial_log_puts(&log_channel, "[child-spawn-parent] PL011 status replies verified v1\n");
#endif
    serial_log_puts(&log_channel, AOS_CHILD_PAIR_DONE);
#ifdef AGENTOS_TRACE_BATCH
#ifdef AGENTOS_TRACE_PAIRED
    if (pair_signals != AOS_CHILD_GENERATIONS)
        fail("[child-spawn-parent] FAIL paired signal count\n");
    serial_log_puts(&log_channel, AOS_CHILD_PAIRED_DONE);
#ifdef AGENTOS_TRACE_FIXED_PRESSURE
    serial_log_puts(&log_channel, AOS_CHILD_PRESSURE_DONE);
#endif
#ifdef AGENTOS_TRACE_ADJACENT
    serial_log_puts(&log_channel, AOS_CHILD_WINDOW_DONE);
#endif
#endif
    serial_log_puts(&log_channel, AOS_CHILD_BATCH_DONE);
#elif defined(AGENTOS_CHILD_SHORT)
    serial_log_puts(&log_channel, AOS_CHILD_SHORT_DONE);
#else
    serial_log_puts(&log_channel, "[child-spawn-parent] default scheduler profile\n");
#endif
    serial_log_puts(&log_channel, AOS_CHILD_MARKER_PEER);
    serial_log_puts(&log_channel, AOS_CHILD_MARKER_RECLAIMED);
#if !defined(AGENTOS_TRACE_BATCH) || defined(AGENTOS_SERIAL_RX_TEST)
    /* Exercise raw 64-bit headers outside the measured pressure window.
     * Use a separate slot so an accepted malformed CLOSE cannot silence
     * the failure report on the original channel. */
    sel4_msg_t probe = {.opcode = MSG_SERIAL_OPEN, .length = sizeof(struct serial_req_open)};
    sel4_msg_t answer = {0};
    sel4_call(log_channel.ep, &probe, &answer);
    uint32_t slot = serial_log_rd32(answer.data, 4);
    if (answer.opcode != SEL4_ERR_OK || answer.length != sizeof(struct serial_reply_open) ||
        serial_log_rd32(answer.data, 0) != SERIAL_OK || slot == log_channel.slot ||
        slot >= SERIAL_MAX_CLIENTS)
        fail("[child-spawn-parent] FAIL header probe open\n");
    serial_log_wr32(probe.data, 0, 1u);
    sel4_call(log_channel.ep, &probe, &answer);
    if (answer.opcode != SEL4_ERR_NO_MEM || answer.length != sizeof(struct serial_reply_open) ||
        serial_log_rd32(answer.data, 0) != SERIAL_ERR_QUOTA || serial_log_rd32(answer.data, 4))
        fail("[child-spawn-parent] FAIL serial slot quota\n");
    probe.opcode = MSG_SERIAL_CLOSE;
    probe.length = sizeof(struct serial_req_close);
    serial_log_wr32(probe.data, 0, slot);
    /* Send nonzero residue through both the syscall registers and the IPC
     * buffer. A rejection must overwrite the full reply in both places. */
    static const unsigned words[] = {8, 8, 8, 0, 3, 7, 9};
    _Static_assert(_SEL4_MR_COUNT == 8, "serial wire frame");
    for (unsigned i = 0; i < sizeof(words) / sizeof(words[0]); ++i) {
        _sel4_msg_to_mrs(&probe);
        for (unsigned j = 3; j <= _SEL4_MR_COUNT; ++j) seL4_SetMR(j, UINT64_MAX);
        if (i < 2) seL4_SetMR(i, seL4_GetMR(i) | (UINT64_C(1) << 32));
        seL4_MessageInfo_t reply = seL4_Call(log_channel.ep,
            seL4_MessageInfo_new(i == 2 ? MSG_SERIAL_STATUS : MSG_SERIAL_CLOSE,
                                 0, 0, words[i]));
        if (seL4_MessageInfo_get_label(reply) != SEL4_ERR_BAD_ARG ||
            seL4_MessageInfo_get_length(reply) != _SEL4_MR_COUNT ||
            seL4_MessageInfo_get_extraCaps(reply) || seL4_MessageInfo_get_capsUnwrapped(reply) ||
            seL4_GetMR(0) != SEL4_ERR_BAD_ARG)
            fail("[child-spawn-parent] FAIL noncanonical header reply\n");
        for (unsigned j = 1; j < _SEL4_MR_COUNT; ++j)
            if (seL4_GetMR(j)) fail("[child-spawn-parent] FAIL serial rejection residue\n");
    }
    probe.opcode = MSG_SERIAL_STATUS;
    probe.length = sizeof(struct serial_req_status);
    for (unsigned i = probe.length; i < sizeof(probe.data); ++i) probe.data[i] = 0xa5;
    status_call(&probe, &answer);
    if (answer.opcode != SEL4_ERR_OK || answer.length != sizeof(struct serial_reply_status) ||
        serial_log_rd32(answer.data, 0) != SERIAL_OK)
        fail("[child-spawn-parent] FAIL malformed header closed slot\n");
    for (unsigned i = answer.length; i < sizeof(answer.data); ++i)
        if (answer.data[i]) fail("[child-spawn-parent] FAIL serial status residue\n");
    probe.opcode = MSG_SERIAL_CLOSE;
    probe.length = sizeof(struct serial_req_close);
    sel4_call(log_channel.ep, &probe, &answer);
    if (answer.opcode != SEL4_ERR_OK || answer.length != 4 ||
        serial_log_rd32(answer.data, 0) != SERIAL_OK)
        fail("[child-spawn-parent] FAIL header probe close\n");
    serial_log_puts(&log_channel, "[child-spawn-parent] OK: malformed headers denied, slot intact\n");
    probe.opcode = MSG_SERIAL_OPEN;
    probe.length = sizeof(struct serial_req_open);
    serial_log_wr32(probe.data, 0, 1u);
    sel4_call(log_channel.ep, &probe, &answer);
    if (answer.opcode != SEL4_ERR_OK || answer.length != sizeof(struct serial_reply_open) ||
        serial_log_rd32(answer.data, 0) != SERIAL_OK ||
        serial_log_rd32(answer.data, 4) != slot)
        fail("[child-spawn-parent] FAIL serial quota reopen\n");
    probe.opcode = MSG_SERIAL_CLOSE;
    probe.length = sizeof(struct serial_req_close);
    serial_log_wr32(probe.data, 0, slot);
    sel4_call(log_channel.ep, &probe, &answer);
    if (answer.opcode != SEL4_ERR_OK || answer.length != sizeof(struct serial_reply_close) ||
        serial_log_rd32(answer.data, 0) != SERIAL_OK)
        fail("[child-spawn-parent] FAIL serial quota release\n");
    serial_log_puts(&log_channel, "[child-spawn-parent] OK: serial quota denied and capacity restored\n");
    /* A valid owned slot alone must never confer baud control. Only
     * the dedicated IRQ image endows this caller with input. */
    sel4_msg_t control = {.opcode = MSG_SERIAL_CONFIGURE,
                          .length = sizeof(struct serial_req_configure)};
    sel4_msg_t denial = {0};
    serial_log_wr32(control.data, 0, log_channel.slot);
    serial_log_wr32(control.data, 4, 115200u);
    sel4_call(log_channel.ep, &control, &denial);
    if (denial.opcode != SEL4_ERR_FORBIDDEN || denial.length != 4 ||
        serial_log_rd32(denial.data, 0) != SERIAL_ERR_DENIED)
        fail("[child-spawn-parent] FAIL serial configuration authority\n");
#ifndef AGENTOS_SERIAL_RX_TEST
    control.opcode = MSG_SERIAL_READ;
    control.length = sizeof(struct serial_req_read);
    serial_log_wr32(control.data, 4, 1u);
    sel4_call(log_channel.ep, &control, &denial);
    if (denial.opcode != SEL4_ERR_FORBIDDEN || denial.length != 4 ||
        serial_log_rd32(denial.data, 0) != SERIAL_ERR_DENIED)
        fail("[child-spawn-parent] FAIL serial input authority\n");
    serial_log_puts(&log_channel, "[child-spawn-parent] OK: serial input denied\n");
#endif
    serial_log_puts(&log_channel, "[child-spawn-parent] OK: serial configuration denied\n");
#endif
    run_generation(0);
    park();
}
