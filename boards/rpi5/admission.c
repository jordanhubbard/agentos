// SPDX-License-Identifier: BSD-2-Clause
#include <stdint.h>
#include <microkit.h>
#include <arm_admission.h>

#define FIRST_PAGE ((uint64_t *)0x4000000u)
#define SECOND_PAGE ((uint64_t *)0x4001000u)
#define A_COUNT ((uint64_t *)0x4002000u)
#define B_COUNT ((uint64_t *)0x4003000u)
#define LOAD(p) __atomic_load_n(p, __ATOMIC_RELAXED)
void notified(microkit_channel ch) { (void)ch; }

#ifdef role_service
// Two instances of this ELF, each with a private writable counter and
// only one client. Neither can invoke the admission service.
void init(void) {}

microkit_msginfo protected(microkit_channel ch, microkit_msginfo m)
{
    static seL4_Word slot;
    if (ch || microkit_msginfo_get_label(m) != REPLACE ||
        microkit_msginfo_get_count(m) != 1) {
        uint64_t count = LOAD(A_COUNT);
#ifdef INJECT_SERVICE
        if (count == FLOOD_MIN + 3) {
            microkit_dbg_puts("AOS node service cross-write attempt\n");
            *(volatile uint64_t *)FIRST_PAGE = 1;
            microkit_dbg_puts("AOS node service write FAILED\n");
        }
#endif
        if (count != UINT64_MAX) __atomic_store_n(A_COUNT, count + 1, __ATOMIC_RELAXED);
        return microkit_msginfo_new(REFUSED, 0);
    }
    seL4_Word next = microkit_mr_get(0);
    microkit_mr_set(0, slot);
    slot = next;
    return microkit_msginfo_new(GRANTED, 1);
}
#elif defined(role_manager)
static unsigned active, retired, epoch = 1;
static int failed;

void init(void)
{
    microkit_pd_stop(FIRST);
#ifndef EXPOSE_SECOND
    microkit_pd_stop(SECOND);
#endif
    microkit_dbg_puts("AOS node admission ready\n");
}

// A passive service can still hold a donated scheduling context after
// the caller is stopped. Stop both before publishing slot availability.
// Neither TCB nor the pending call is ever reused.
static void stop_pair(unsigned id)
{
    microkit_pd_stop(id);
    microkit_pd_stop(id == FIRST ? 3 : 4);
}

static void retire(void)
{
    stop_pair(active);
    retired |= active;
    active = 0;
    epoch++;
}

seL4_Bool fault(microkit_child child, microkit_msginfo m, microkit_msginfo *reply)
{
    (void)reply;
    // Fault endpoint badges identify the child, not the validity of the
    // supplied message. No fault payload can select a different victim.
    if (!active || (child != active && child != active + 2)) {
        stop_pair(FIRST);
        stop_pair(SECOND);
        failed = 1;
        microkit_dbg_puts("AOS node unexpected fault FAILED\n");
    } else {
        unsigned victim = active;
        int cross_write = child == victim &&
            microkit_msginfo_get_label(m) == seL4_Fault_VMFault &&
            microkit_msginfo_get_count(m) == seL4_VMFault_Length &&
            !microkit_mr_get(seL4_VMFault_PrefetchFault) &&
            microkit_mr_get(seL4_VMFault_Addr) ==
                (uintptr_t)(victim == FIRST ? SECOND_PAGE : FIRST_PAGE) &&
            (microkit_mr_get(seL4_VMFault_FSR) & 64u);
        int service_write = child == 3 && microkit_msginfo_get_label(m) == seL4_Fault_VMFault &&
            microkit_msginfo_get_count(m) == seL4_VMFault_Length &&
            !microkit_mr_get(seL4_VMFault_PrefetchFault) &&
            microkit_mr_get(seL4_VMFault_Addr) == (uintptr_t)FIRST_PAGE &&
            (microkit_mr_get(seL4_VMFault_FSR) & 64u);
        int status_call = child == FIRST && microkit_msginfo_get_label(m) == STATUS &&
                          !microkit_msginfo_get_count(m);
        retire();
        if (cross_write)
            microkit_dbg_puts(victim == FIRST ? "AOS node cross-write fault retired=1\n" :
                                               "AOS node cross-write fault retired=2\n");
        else if (service_write)
            microkit_dbg_puts("AOS node service fault retired=1\n");
        else if (status_call)
            microkit_dbg_puts("AOS node fault route status retired=1\n");
        else
            microkit_dbg_puts("AOS node quarantined active pair\n");
    }
    return seL4_False;
}

microkit_msginfo protected(microkit_channel ch, microkit_msginfo m)
{
    seL4_Word op = microkit_msginfo_get_label(m);
    unsigned words = microkit_msginfo_get_count(m);
    if (failed || ch != CONTROL) {
        return microkit_msginfo_new(REFUSED, 0);
    }
    if (op == STATUS && !words) {
        microkit_mr_set(0, active);
        microkit_mr_set(1, epoch);
        microkit_mr_set(2, retired);
        microkit_mr_set(3, LOAD(FIRST_PAGE));
        microkit_mr_set(4, LOAD(SECOND_PAGE));
        microkit_mr_set(5, LOAD(A_COUNT));
        microkit_mr_set(6, LOAD(B_COUNT));
        return microkit_msginfo_new(GRANTED, STATUS_WORDS);
    }
    if (words != 2 || microkit_mr_get(1) != epoch)
        return microkit_msginfo_new(REFUSED, 0);
    seL4_Word id = microkit_mr_get(0);
    if (id != FIRST && id != SECOND) return microkit_msginfo_new(REFUSED, 0);
    if (op == START && !active && !(retired & id)) {
        active = id;
        microkit_pd_resume(id);
        microkit_dbg_puts(id == FIRST ? "AOS node resumed=1\n" : "AOS node resumed=2\n");
    } else if (op == STOP && active == id) {
        retire();
        microkit_dbg_puts("AOS node eviction complete\n");
    } else return microkit_msginfo_new(REFUSED, 0);
    return microkit_msginfo_new(GRANTED, 0);
}
#else
static int command(unsigned op, uint64_t id, uint64_t epoch, unsigned words, unsigned want)
{
    microkit_mr_set(0, id);
    microkit_mr_set(1, epoch);
    microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(op, words));
    return microkit_msginfo_get_label(m) == want && !microkit_msginfo_get_count(m);
}

#ifdef role_controller
static int status(unsigned id, unsigned epoch, unsigned retired)
{
    microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(STATUS, 0));
    return microkit_msginfo_get_label(m) == GRANTED &&
           microkit_msginfo_get_count(m) == STATUS_WORDS &&
           microkit_mr_get(0) == id && microkit_mr_get(1) == epoch &&
           microkit_mr_get(2) == retired;
}

void init(void)
{
    if (!status(0, 1, 0) || microkit_mr_get(3) || microkit_mr_get(4) ||
        microkit_mr_get(5) || microkit_mr_get(6)) {
        microkit_dbg_puts("AOS node premature execution FAILED\n");
        return;
    }
    if (!command(START, FIRST, 1, 1, REFUSED) ||
        !command(START, UINT64_C(0x100000001), 1, 2, REFUSED) ||
        !command(START, FIRST, 1, 2, GRANTED)) goto fail;
#if defined(INJECT_CRASH) || defined(INJECT_RAW) || defined(INJECT_SERVICE)
    // QEMU-only injections follow exactly FLOOD_MIN completed flood replies.
    uint64_t last = FLOOD_MIN;
    for (;;) {
        microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(STATUS, 0));
        if (microkit_msginfo_get_label(m) != GRANTED ||
            microkit_msginfo_get_count(m) != STATUS_WORDS) goto fail;
        if (!microkit_mr_get(0) && microkit_mr_get(1) == 2 &&
            microkit_mr_get(2) == FIRST) break;
        if (microkit_mr_get(0) != FIRST || microkit_mr_get(1) != 1 ||
            microkit_mr_get(2) || microkit_mr_get(4) || microkit_mr_get(6)) goto fail;
    }
    if (microkit_mr_get(3) != last || microkit_mr_get(5) != last + 3) goto fail;
#else
    uint64_t last = 0;
    unsigned samples = 0;
    while (samples < 3 || last < FLOOD_MIN) {
        if (!status(FIRST, 1, 0) || microkit_mr_get(4) || microkit_mr_get(6)) goto fail;
        uint64_t now = microkit_mr_get(3);
        // Two initial management calls and one malformed request precede
        // the flood. A suspended call may have counted but not yet returned.
        if (now < last || (now && microkit_mr_get(5) < now + 3)) goto fail;
        if (now > last) { last = now; samples++; }
    }
    microkit_dbg_puts("AOS node private IPC flood replies>=4096\n");
    if (!command(START, SECOND, 1, 2, REFUSED) ||
        !command(STOP, FIRST, 2, 2, REFUSED) ||
        !command(STOP, SECOND, 1, 2, REFUSED) ||
        !command(STOP, FIRST, 1, 2, GRANTED) ||
        !status(0, 2, FIRST)) goto fail;
#endif
    uint64_t frozen = microkit_mr_get(3), denials = microkit_mr_get(5);
    if (frozen < last || denials < frozen + 3 || denials > frozen + 4 ||
        microkit_mr_get(4) || microkit_mr_get(6) ||
        !command(START, FIRST, 2, 2, REFUSED) ||
        !command(START, SECOND, 1, 2, REFUSED) ||
        !command(START, SECOND, 2, 2, GRANTED)) goto fail;
    for (unsigned i = 0; i < 4096; i++) {
        if (!status(0, 3, 3) || microkit_mr_get(3) != frozen ||
            microkit_mr_get(4) != 1 || microkit_mr_get(5) != denials ||
            microkit_mr_get(6) != 3) goto fail;
    }
    if (!command(START, SECOND, 3, 2, REFUSED)) goto fail;
    if (denials > UINT32_MAX) goto fail;
    microkit_dbg_puts("AOS node frozen replies=");
    microkit_dbg_put32(frozen);
    microkit_dbg_puts(" denied=");
    microkit_dbg_put32(denials);
    microkit_dbg_puts("\n");
#if defined(INJECT_CRASH) || defined(INJECT_RAW) || defined(INJECT_SERVICE)
    microkit_dbg_puts("AOS node PASS quarantine=1 successor=2 stable=4096\n");
#else
    microkit_dbg_puts("AOS node PASS capacity=1 progress>=3 retired=2 stable=4096\n");
#endif
    return;
fail:
    microkit_dbg_puts("AOS node admission FAILED\n");
}
#else
static int replace(seL4_Word value, seL4_Word previous)
{
    microkit_mr_set(0, value);
    microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(REPLACE, 1));
    return microkit_msginfo_get_label(m) == GRANTED &&
           microkit_msginfo_get_count(m) == 1 && microkit_mr_get(0) == previous;
}

void init(void)
{
    if (!command(STOP, FIRST, 1, 2, REFUSED) ||
        !command(STATUS, 0, 0, 0, REFUSED)) {
        microkit_dbg_puts("AOS node escalation FAILED\n");
        return;
    }
    if (!replace(42, 0) || !command(REPLACE, 1, 2, 2, REFUSED) || !replace(43, 42)) {
        microkit_dbg_puts("AOS node private IPC FAILED\n");
        return;
    }
#ifdef role_first
    for (uint64_t i = 1;; i++) {
        if (!command(STATUS, 0, 0, 0, REFUSED)) {
            microkit_dbg_puts("AOS node flood FAILED\n");
            return;
        }
        __atomic_store_n(FIRST_PAGE, i, __ATOMIC_RELAXED);
#if defined(INJECT_CRASH) || defined(INJECT_RAW)
        if (i == FLOOD_MIN) {
#ifdef INJECT_CRASH
            microkit_dbg_puts("AOS node first cross-write attempt\n");
            *(volatile uint64_t *)SECOND_PAGE = 1;
#else
            // Slot 2 is the fault route in the reviewed SDK CNode report.
            microkit_dbg_puts("AOS node first raw status attempt\n");
            (void)seL4_Call(2, microkit_msginfo_new(STATUS, 0));
#endif
            microkit_dbg_puts("AOS node fault injection returned FAILED\n");
            return;
        }
#endif
    }
#else
    __atomic_store_n(SECOND_PAGE, 1, __ATOMIC_RELAXED);
    *(volatile uint64_t *)FIRST_PAGE = 0;
    microkit_dbg_puts("AOS node cross-write FAILED\n");
#endif
}
#endif
#endif
