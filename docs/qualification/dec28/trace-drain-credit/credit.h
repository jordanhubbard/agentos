// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "../trace-pair-span/span.h"

/* Only the sole writer keeps this position. It comes from the acquire
 * that ended the previous drain. Still reject a changed cursor, reset
 * or wrap and use the checked ordinary reservation in those cases. */
static inline __attribute__((always_inline))
int start_drained(aos_log_ring_t *ring, const char *event, uint32_t *token,
                  uint32_t drained)
{
    if (drained > AOS_LOG_DATA - PAIR_BYTES || ring->magic != AOS_LOG_MAGIC ||
        __atomic_load_n(&ring->head, __ATOMIC_RELAXED) != drained ||
        __atomic_load_n(&ring->tail, __ATOMIC_RELAXED) != drained)
        return start_pair(ring, event, token);
    volatile uint8_t *dst = ring->data + drained;
    for (unsigned i = 0; i < DIRECT_BYTES; ++i) dst[i] = event[i];
    *token = drained + DIRECT_BYTES;
    __atomic_store_n(&ring->head, *token, __ATOMIC_RELEASE);
    return 1;
}
