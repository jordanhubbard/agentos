// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#define start_pair byte_start_pair
#include "../../dec28/trace-pair-span/span.h"
#undef start_pair

/* Exact widths and two independent releases as in the byte-span pilot.
 * The input may start at any address. Never read past byte 18. */
static inline __attribute__((always_inline))
int start_pair(aos_log_ring_t *ring, const char *event, uint32_t *token)
{
    uint32_t head = __atomic_load_n(&ring->head, __ATOMIC_RELAXED);
#ifndef TRACE_PEEL_ODD
    if (head & 1u) return byte_start_pair(ring, event, token);
#endif
    uint32_t tail = __atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE);
    if (ring->magic != AOS_LOG_MAGIC || head > AOS_LOG_DATA - PAIR_BYTES ||
        tail >= AOS_LOG_DATA ||
        (tail > head ? tail : tail + AOS_LOG_DATA) - head <= PAIR_BYTES) {
        *token = 0;
        return aos_log_ring_append(ring, event, DIRECT_BYTES) == DIRECT_BYTES;
    }

    _Static_assert(DIRECT_BYTES == 19, "peer payload");
    _Static_assert(offsetof(aos_log_ring_t, data) % 2 == 0, "aligned data");
    uint8_t *dst = ring->data + head;
#ifdef TRACE_PEEL_ODD
    unsigned prefix = head & 1u;
    if (prefix) dst[0] = event[0];
    dst += prefix;
    event += prefix;
#else
    const unsigned prefix = 0;
#endif
    for (unsigned i = 0; i < 18; i += 2) {
        uint16_t pair;
        __builtin_memcpy(&pair, event + i, 2);
        __builtin_memcpy(__builtin_assume_aligned(dst + i, 2), &pair, 2);
    }
    if (!prefix) dst[18] = event[18];
    *token = head + DIRECT_BYTES;
    __atomic_store_n(&ring->head, *token, __ATOMIC_RELEASE);
    return 1;
}
