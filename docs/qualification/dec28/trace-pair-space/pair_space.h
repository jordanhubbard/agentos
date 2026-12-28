/* SPDX-License-Identifier: BSD-2-Clause */
#pragma once
#include <platform/log_ring.h>

/* Private SPSC pilot. No other producer may use the ring between
 * calls. The consumer can advance tail through the direct record but
 * cannot take space from this producer. Never expose the second
 * record at the first release. Zero is the fallback token. */
enum { DIRECT_BYTES = 19, BATCH_BYTES = 75, PAIR_BYTES = DIRECT_BYTES + BATCH_BYTES };

static inline __attribute__((always_inline))
int start_pair(aos_log_ring_t *ring, const char *event, uint32_t *token)
{
    *token = 0;
    uint32_t head = __atomic_load_n(&ring->head, __ATOMIC_RELAXED);
    uint32_t tail = __atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE);
    if (ring->magic != AOS_LOG_MAGIC || head > AOS_LOG_DATA - PAIR_BYTES ||
        tail >= AOS_LOG_DATA ||
        (tail > head ? tail : tail + AOS_LOG_DATA) - head <= PAIR_BYTES)
        return aos_log_ring_append(ring, event, DIRECT_BYTES) == DIRECT_BYTES;
    volatile uint8_t *dst = ring->data + head;
    for (unsigned i = 0; i < DIRECT_BYTES; i++) dst[i] = event[i];
    *token = head + DIRECT_BYTES;
    __atomic_store_n(&ring->head, *token, __ATOMIC_RELEASE);
    return 1;
}

static inline __attribute__((always_inline))
int finish_pair(aos_log_ring_t *ring, const char *line, uint32_t token)
{
    if (!token)
        return aos_log_ring_append(ring, line, BATCH_BYTES) == BATCH_BYTES;
    __builtin_memcpy(ring->data + token, line, BATCH_BYTES);
    uint32_t head = token + BATCH_BYTES;
    __atomic_store_n(&ring->head, head == AOS_LOG_DATA ? 0 : head, __ATOMIC_RELEASE);
    return 1;
}
