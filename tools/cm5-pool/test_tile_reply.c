// SPDX-License-Identifier: BSD-2-Clause
#include "contracts/compute_tile.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

int main(void) {
  uint32_t input[AOS_TILE_WORDS], output[AOS_TILE_WORDS];
  struct aos_tile r = {.generation = 20, .status = AOS_TILE_OK};
  for (unsigned n = 1; n <= AOS_TILE_WORDS; ++n) {
    r.offset = AOS_TILE_POINTS - n;
    r.count = n;
    unsigned i = n - 1;
    unsigned a = (17 * i) & 255, b = (i + 21) & 255, c = (255 - i) & 255;
    input[i] = a | b << 8 | c << 16;
    r.words[i] = (a + b + b + c) / 4;
    memset(output, 0xff, sizeof(output));
    assert(aos_tile_copy_stencil(&r, input, output, n));
    assert(!memcmp(output, r.words, n * sizeof(*output)));
    for (unsigned j = n; j < AOS_TILE_WORDS; ++j)
      assert(output[j] == UINT32_MAX);
    memset(output, 0xff, sizeof(output));
    for (unsigned j = 0; j < AOS_TILE_WORDS; ++j) {
      r.words[j] ^= 1;
      assert(!aos_tile_copy_stencil(&r, input, output, n));
      r.words[j] ^= 1;
    }
    r.words[i] |= 1u << 24;
    assert(!aos_tile_copy_stencil(&r, input, output, n));
    r.words[i] &= 255;
    input[i] |= 1u << 24;
    assert(!aos_tile_copy_stencil(&r, input, output, n));
    input[i] &= 0xffffff;
    for (unsigned j = 0; j < AOS_TILE_WORDS; ++j)
      assert(output[j] == UINT32_MAX);
  }
  assert(!aos_tile_copy_stencil(&r, input, output, 0));
  assert(!aos_tile_copy_stencil(&r, input, output, UINT32_MAX));
  puts("PASS native stencil reply lengths 1..480, active and unused words, atomic rejection");
}
