// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "../trace-pair-space/pair_space.h"

enum { HEADER_BYTES = 10, DECISIONS = 64 };
_Static_assert(HEADER_BYTES + DECISIONS + 1 == BATCH_BYTES, "decision layout");

/* A nonzero token comes only from start_pair on this same private ring.
 * Until publish_span the consumer may read up to, but excluding, token.
 * The sole producer must fill every decision and do no intervening append. */
static inline __attribute__((always_inline))
char *decision_span(aos_log_ring_t *ring, char *line, uint32_t token)
{
    if (!token) return line + HEADER_BYTES;
    char *dst = (char *)ring->data + token;
    for (unsigned i = 0; i < HEADER_BYTES; ++i) dst[i] = line[i];
    dst[BATCH_BYTES - 1] = line[BATCH_BYTES - 1];
    return dst + HEADER_BYTES;
}

static inline __attribute__((always_inline))
int publish_span(aos_log_ring_t *ring, const char *line, uint32_t token)
{
    if (!token) return finish_pair(ring, line, 0);
    uint32_t head = token + BATCH_BYTES;
    __atomic_store_n(&ring->head, head == AOS_LOG_DATA ? 0 : head, __ATOMIC_RELEASE);
    return 1;
}
