// SPDX-License-Identifier: BSD-2-Clause
#include "queue.h"
#include <assert.h>
#include <stdio.h>

enum { MAX_WORDS = POOL_NODES * POOL_MAX_CHUNK };
static uint32_t arena[2 * MAX_WORDS];

int main(void) {
  assert(!pool_ranges_valid(NULL, arena, 0));
  assert(!pool_ranges_valid(arena, arena + 1, 7679));
  assert(!pool_ranges_valid(arena + 1, arena, 7679));
  assert(!pool_buffers_valid(NULL, arena, 0));
  assert(!pool_buffers_valid(NULL, arena, 23));
  assert(!pool_buffers_valid(NULL, arena, MAX_WORDS + 1));
  assert(!pool_buffers_valid(NULL, arena, UINT32_MAX));
  for (uint32_t n = 24; n <= MAX_WORDS; ++n) {
    assert(pool_buffers_valid(NULL, arena, n));
    assert(!pool_buffers_valid(arena, NULL, n));
    assert(!pool_buffers_valid(arena, arena, n));
    assert(!pool_buffers_valid(arena, arena + n - 1, n));
    assert(!pool_buffers_valid(arena + n - 1, arena, n));
    assert(pool_buffers_valid(arena, arena + n, n));
    assert(pool_buffers_valid(arena + n, arena, n));
    // Synthetic aligned addresses for integer overflow checks only.
    uintptr_t last = UINTPTR_MAX - (n * sizeof(uint32_t) - 1);
    uint32_t *wrap = (uint32_t *)(last + sizeof(uint32_t));
    assert(pool_buffers_valid(NULL, (uint32_t *)last, n));
    assert(!pool_buffers_valid(NULL, wrap, n));
    assert(!pool_buffers_valid(wrap, arena, n));
  }
  printf("PASS: disjoint map buffers at all %u legal lengths\n", MAX_WORDS - 23);
}
