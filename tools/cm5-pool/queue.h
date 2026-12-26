// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "worker.h"
#include <stdbool.h>
#include <string.h>

// Validate the entire map before any tile can overwrite later input or
// change the verifier's reference data. Hosted Linux uses flat addresses.
static inline bool pool_buffers_valid(const uint32_t *input, uint32_t *output,
                                      uint32_t count) {
  if (!output || count < POOL_NODES * POOL_CORES ||
      count > POOL_NODES * POOL_MAX_CHUNK)
    return false;
  uintptr_t bytes = count * sizeof(*output);
  uintptr_t src = (uintptr_t)input, dst = (uintptr_t)output;
  if (dst > UINTPTR_MAX - (bytes - 1))
    return false;
  if (!input)
    return true;
  if (src > UINTPTR_MAX - (bytes - 1))
    return false;
  return (src < dst ? dst - src : src - dst) >= bytes;
}

// One coordinator and one outstanding assignment per supervisor.
// The caller validates a receipt against the slot before retiring it.
struct slot {
  uint32_t h[HEADER_WORDS];
  unsigned completed;
  int offline;
};
struct work_queue {
  struct slot slots[POOL_NODES];
  uint32_t tasks[2 * POOL_TILES][HEADER_WORDS];
  uint32_t next, tail, tiles, done;
};
static inline void partition(struct work_queue *q, uint32_t generation,
                             uint32_t count) {
  *q = (struct work_queue){0};
  q->tiles = count / POOL_CORES;
  if (q->tiles > POOL_TILES)
    q->tiles = POOL_TILES;
  q->tail = q->tiles;
  uint32_t offset = 0;
  for (uint32_t i = 0; i < q->tiles; i++) {
    uint32_t n = count / q->tiles + (i < count % q->tiles);
    uint32_t h[HEADER_WORDS] = {generation, offset, n, 0};
    memcpy(q->tasks[i], h, sizeof(h));
    offset += n;
  }
}
static inline bool assign_tile(struct work_queue *q, struct slot *s) {
  if (s->offline || s->h[LENGTH] || q->next == q->tail)
    return false;
  memcpy(s->h, q->tasks[q->next++], sizeof(s->h));
  return true;
}
static inline bool retire_tile(struct work_queue *q, struct slot *s,
                               bool success) {
  if (!s->h[LENGTH])
    return false;
  if (success) {
    s->completed++;
    q->done++;
  } else {
    if (s->h[ATTEMPT] || q->tail >= 2 * POOL_TILES)
      return false;
    s->offline = 1;
    s->h[ATTEMPT] = 1;
    memcpy(q->tasks[q->tail++], s->h, sizeof(s->h));
  }
  s->h[LENGTH] = 0;
  return true;
}
