// SPDX-License-Identifier: BSD-2-Clause
#include <stdint.h>
#include <microkit.h>
#include <arm_admission.h>

#define FIRST_PAGE ((uint64_t *)0x4000000u)
#define SECOND_PAGE ((uint64_t *)0x4001000u)
#define LOAD(p) __atomic_load_n(p, __ATOMIC_RELAXED)
void notified(microkit_channel ch) { (void)ch; }

#ifdef role_manager
static unsigned active, retired, refused, epoch = 1;
static int failed;

void init(void)
{
    microkit_pd_stop(FIRST);
#ifndef EXPOSE_SECOND
    microkit_pd_stop(SECOND);
#endif
    microkit_dbg_puts("AOS node admission ready\n");
}

static void retire(void)
{
    microkit_pd_stop(active);
    retired |= active;
    active = 0;
    epoch++;
}

seL4_Bool fault(microkit_child child, microkit_msginfo m, microkit_msginfo *reply)
{
    (void)reply;
    if (child != SECOND || active != child ||
        microkit_msginfo_get_label(m) != seL4_Fault_VMFault ||
        microkit_msginfo_get_count(m) != seL4_VMFault_Length ||
        microkit_mr_get(seL4_VMFault_PrefetchFault) ||
        microkit_mr_get(seL4_VMFault_Addr) != (uintptr_t)FIRST_PAGE ||
        !(microkit_mr_get(seL4_VMFault_FSR) & 64u)) {
        microkit_pd_stop(child);
        if (active && active != child) microkit_pd_stop(active);
        failed = 1;
        microkit_dbg_puts("AOS node unexpected fault FAILED\n");
    } else {
        retire();
        microkit_dbg_puts("AOS node cross-write fault retired=2\n");
    }
    return seL4_False;
}

microkit_msginfo protected(microkit_channel ch, microkit_msginfo m)
{
    seL4_Word op = microkit_msginfo_get_label(m);
    unsigned words = microkit_msginfo_get_count(m);
    if (failed || ch != CONTROL) {
        if (ch == FIRST || ch == SECOND) refused |= ch;
        return microkit_msginfo_new(REFUSED, 0);
    }
    if (op == STATUS && !words) {
        microkit_mr_set(0, active);
        microkit_mr_set(1, epoch);
        microkit_mr_set(2, retired);
        microkit_mr_set(3, refused);
        microkit_mr_set(4, LOAD(FIRST_PAGE));
        microkit_mr_set(5, LOAD(SECOND_PAGE));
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
static int status(unsigned id, unsigned epoch, unsigned retired, unsigned refused)
{
    microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(STATUS, 0));
    return microkit_msginfo_get_label(m) == GRANTED &&
           microkit_msginfo_get_count(m) == STATUS_WORDS &&
           microkit_mr_get(0) == id && microkit_mr_get(1) == epoch &&
           microkit_mr_get(2) == retired && microkit_mr_get(3) == refused;
}

void init(void)
{
    if (!status(0, 1, 0, 0) || microkit_mr_get(4) || microkit_mr_get(5)) {
        microkit_dbg_puts("AOS node premature execution FAILED\n");
        return;
    }
    if (!command(START, FIRST, 1, 1, REFUSED) ||
        !command(START, UINT64_C(0x100000001), 1, 2, REFUSED) ||
        !command(START, FIRST, 1, 2, GRANTED)) goto fail;
    uint64_t last = 0;
    for (unsigned i = 0; i < 3;) {
        if (!status(FIRST, 1, 0, FIRST) || microkit_mr_get(5)) goto fail;
        uint64_t now = microkit_mr_get(4);
        if (now > last) { last = now; i++; }
    }
    if (!command(START, SECOND, 1, 2, REFUSED) ||
        !command(STOP, FIRST, 2, 2, REFUSED) ||
        !command(STOP, SECOND, 1, 2, REFUSED) ||
        !command(STOP, FIRST, 1, 2, GRANTED) ||
        !status(0, 2, FIRST, FIRST)) goto fail;
    uint64_t frozen = microkit_mr_get(4);
    if (frozen < last || microkit_mr_get(5) ||
        !command(START, FIRST, 2, 2, REFUSED) ||
        !command(START, SECOND, 1, 2, REFUSED) ||
        !command(START, SECOND, 2, 2, GRANTED)) goto fail;
    for (unsigned i = 0; i < 4096; i++) {
        if (!status(0, 3, 3, 3) || microkit_mr_get(4) != frozen ||
            microkit_mr_get(5) != 1) goto fail;
    }
    if (!command(START, SECOND, 3, 2, REFUSED)) goto fail;
    microkit_dbg_puts("AOS node PASS capacity=1 progress=3 retired=2 stable=4096\n");
    return;
fail:
    microkit_dbg_puts("AOS node admission FAILED\n");
}
#else
void init(void)
{
    if (!command(STOP, FIRST, 1, 2, REFUSED) ||
        !command(STATUS, 0, 0, 0, REFUSED)) {
        microkit_dbg_puts("AOS node escalation FAILED\n");
        return;
    }
#ifdef role_first
    for (uint64_t i = 1;; i++) __atomic_store_n(FIRST_PAGE, i, __ATOMIC_RELAXED);
#else
    __atomic_store_n(SECOND_PAGE, 1, __ATOMIC_RELAXED);
    *(volatile uint64_t *)FIRST_PAGE = 0;
    microkit_dbg_puts("AOS node cross-write FAILED\n");
#endif
}
#endif
#endif
