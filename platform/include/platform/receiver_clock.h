#ifndef AOS_RECEIVER_CLOCK_H
#define AOS_RECEIVER_CLOCK_H
#include <stdint.h>

/* Single-client QEMU ARM diagnostic. Same physical counter as the VMM
 * activation trace. Keep the first observation local until delivery. */
static inline uint64_t aos_receiver_ticks(void)
{
    uint64_t ticks;
    __asm__ volatile("isb; mrs %0, cntpct_el0" : "=r"(ticks) :: "memory");
    return ticks;
}

static inline void aos_receiver_hex(char *out, uint64_t ticks)
{
    for (unsigned i = 0; i < 16; ++i)
        out[i] = "0123456789abcdef"[(ticks >> (60 - 4 * i)) & 15];
}
#endif
