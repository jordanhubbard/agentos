// SPDX-License-Identifier: BSD-2-Clause
#include "pool.h"
#include <assert.h>
#include <stddef.h>
#include <string.h>

static unsigned map;

// Feed the independent whole-map implementation through the same validator
// used by workers. Exercise periodic edges, partial windows and map replay.
void pool_map(enum pool_stage stage, const uint32_t *input, uint32_t *output,
              uint32_t count) {
  assert(stage == CPU_ONLY && input && output);
  ++map;
  assert(pool_input_valid(map, 0, input, count));
  assert(!pool_input_valid(map, 0, NULL, count));
  assert(!pool_input_valid(map, 0, input, 0));
  assert(!pool_input_valid(map, 0, input, UINT32_MAX));
  assert(!pool_input_valid(map, UINT32_MAX, input, 1));
  assert(!pool_input_valid(map, count - 1, input, 2));
  assert(!pool_input_valid(map - 1, 0, input, count));
  assert(!pool_input_valid(map + 1, 0, input, count));
  for (unsigned i = 0; i < count; ++i) {
    uint32_t word = input[i];
    assert(pool_input_valid(map, i, &word, 1));
    for (unsigned lane = 0; lane < 4; ++lane) {
      uint32_t bad = word ^ (1u << (8 * lane));
      assert(!pool_input_valid(map, i, &bad, 1));
    }
    output[i] = ((word & 255) + 2 * ((word >> 8) & 255) + (word >> 16)) / 4;
  }
  uint32_t tail[129];
  unsigned start = count - 129;
  memcpy(tail, input + start, sizeof(tail));
  assert(pool_input_valid(map, start, tail, 129));
  assert(!pool_input_valid(map, start - 1, tail, 129));
  tail[128] ^= 1u << 16;
  assert(!pool_input_valid(map, start, tail, 129));
}

int main(void) {
  int result = pool_main();
  assert(!result && map == 6);
  return result;
}
