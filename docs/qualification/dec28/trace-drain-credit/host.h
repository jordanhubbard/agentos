// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "credit.h"

/* Existing host drivers supply a fresh ring or run a concurrent drain.
 * Obtain the same acquire witness before offering reusable space. */
static inline int host_start(aos_log_ring_t *r, const char *src, uint32_t *token)
{
    uint32_t tail = __atomic_load_n(&r->tail, __ATOMIC_ACQUIRE);
    return start_drained(r, src, token, tail);
}
#define start_pair host_start
