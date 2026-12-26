// SPDX-License-Identifier: BSD-2-Clause
// QEMU-only comparison. The normal media build never compiles this file.
#if defined(role_observer) || defined(role_worker)
enum { BATCH = 20000, ROUNDS = 24, END_BATCH = 42 };
static inline int traced(unsigned round) { return ((round + 1) / 2) & 1; }
#endif

#if defined(role_observer)
#define protected recording_call
#include "probe.c"
#undef protected

microkit_msginfo protected(microkit_channel ch, microkit_msginfo m)
{
    static unsigned round, swaps;
    static uint64_t before;
    if (ch || round >= ROUNDS) return microkit_msginfo_new(DENIED, 0);
    if (microkit_msginfo_get_label(m) == END_BATCH) {
        if (microkit_msginfo_get_count(m) || swaps != BATCH ||
            newest != before + (traced(round) ? BATCH : 0))
            return microkit_msginfo_new(DENIED, 0);
        swaps = 0;
        round++;
        return microkit_msginfo_new(ACK, 0);
    }
    if (microkit_msginfo_get_label(m) == SWAP) {
        if (!swaps++) before = newest;
        if (!traced(round)) return service(ch, m);
    }
    return recording_call(ch, m);
}
#elif defined(role_worker)
#define init ordinary_worker
#include "probe.c"
#undef init

void init(void)
{
    microkit_dbg_puts("agentOS ARM worker entered\n");
    for (unsigned i = 0; i < 3; ++i) {
        microkit_msginfo m;
        do {
            microkit_mr_set(0, i);
            m = microkit_ppcall(0, microkit_msginfo_new(SAMPLE, 1));
        } while (microkit_msginfo_get_label(m) == RETRY);
        if (microkit_msginfo_get_label(m) != ACK || microkit_msginfo_get_count(m) != 2 ||
            microkit_mr_get(0) != ~(seL4_Word)i || microkit_mr_get(1)) goto fail;
    }
    unsigned value = 0;
    for (unsigned r = 0; r < ROUNDS; ++r) {
        microkit_dbg_puts(traced(r) ? "audit-cost on!\n" : "audit-cost off\n");
        for (unsigned i = 0; i < BATCH; ++i, ++value)
            if (!swap(1, value + 1, value, 1)) goto fail;
        microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(END_BATCH, 0));
        if (microkit_msginfo_get_label(m) != ACK || microkit_msginfo_get_count(m)) goto fail;
    }
    microkit_dbg_puts("audit-cost end\n");
    return;
fail:
    microkit_dbg_puts("audit-cost FAILED\n");
}
#elif defined(role_collector)
#include <microkit.h>
void init(void) {}
void notified(microkit_channel ch) { (void)ch; }
#else
#include "probe.c"
#endif
