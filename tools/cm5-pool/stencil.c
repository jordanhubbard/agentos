// SPDX-License-Identifier: BSD-2-Clause
// Six steps of a periodic, one-dimensional heat stencil. The caller
// supplies the halo values even across tile boundaries.
#include "pool.h"
#if !defined(AOS_STENCIL_PARENT) && !defined(CM5_GATEWAY)
uint32_t pool_transform(uint32_t v, uint32_t i) {
  (void)i;
  return ((v & 255u) + 2 * ((v >> 8) & 255u) + (v >> 16)) / 4;
}
#endif

#ifndef AOS_STENCIL_CHILD
#ifdef AOS_STENCIL_PARENT
#include "contracts/compute_tile.h"
enum { N = AOS_TILE_POINTS };
void native_step(unsigned step, unsigned sum);
#else
#include <stdio.h>
#ifdef CM5_GATEWAY
#include "contracts/compute_link.h"
enum { N = AOS_LINK_POINTS };
#else
enum { N = 32771 };
#endif
#endif
static uint32_t values[N], packed[N], reference[N], next[N];
enum { STENCIL_STEPS = 6 };
#ifdef CM5_WORKLOAD_LIMITS
#ifdef CM5_GATEWAY
_Static_assert((unsigned)STENCIL_STEPS == AOS_LINK_MAPS, "native map count");
#endif
struct pool_profile pool_profile(uint32_t map) {
  return (struct pool_profile){map && map <= STENCIL_STEPS ? N : 0, CPU_ONLY, 1};
}
int pool_input_valid(const uint32_t *words, uint32_t count) {
  // Exactly three packed eight-bit halo values.
  for (uint32_t i = 0; i < count; ++i)
    if (words[i] >> 24)
      return 0;
  return 1;
}
#endif

#ifndef AOS_STENCIL_PARENT
int pool_verify(enum pool_stage stage, const uint32_t *input, uint32_t offset,
                const uint32_t *tile, uint32_t count) {
  if (stage != CPU_ONLY || input != packed)
    return 0;
  for (uint32_t j = 0; j < count; j++)
    if (tile[j] != next[offset + j])
      return 0;
  return 1;
}
#endif

int pool_main(void) {
  for (unsigned i = 0; i < N; i++)
    reference[i] = values[i] = (i * 73u + i / 11u) % 251;
  for (unsigned step = 1; step <= STENCIL_STEPS; step++) {
    for (unsigned i = 0; i < N; i++) {
      unsigned l = i ? i - 1 : N - 1, r = i + 1 < N ? i + 1 : 0;
      packed[i] = values[l] | (values[i] << 8) | (values[r] << 16);
      next[i] = (reference[(i + N - 1) % N] + 2 * reference[i] +
                 reference[(i + 1) % N]) /
                4;
    }
    pool_map(CPU_ONLY, packed, values, N);
    unsigned sum = 0;
    for (unsigned i = 0; i < N; i++) {
      if (values[i] != next[i])
        return 1;
      reference[i] = next[i];
      sum += values[i];
    }
#ifdef AOS_STENCIL_PARENT
    native_step(step, sum);
#else
    printf("{\"step\":%u,\"points\":%u,\"sum\":%u,\"verified\":true}\n", step,
           N, sum);
#endif
  }
  return 0;
}
#endif
