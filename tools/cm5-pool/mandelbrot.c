// SPDX-License-Identifier: BSD-2-Clause
#include "pool.h"
#include <stdio.h>

enum { WIDTH = 512, HEIGHT = 384, COUNT = WIDTH * HEIGHT, SCALE = 4096 };
#ifdef CM5_FLEET_SCOPE
struct pool_profile pool_profile(uint32_t map) {
  if (map == 1)
    return (struct pool_profile){COUNT, CPU_ONLY, 0};
  if (map == 2)
    return (struct pool_profile){COUNT, CPU_THEN_COMPUTE, 1};
  return (struct pool_profile){0};
}
int pool_input_valid(uint32_t map, uint32_t offset, const uint32_t *words,
                     uint32_t count) {
  if (map != 2 || !words || !count || offset >= COUNT || count > COUNT - offset)
    return 0;
  // Only the offload map supplies words. Every lane must use its index.
  for (uint32_t i = 0; i < count; ++i)
    if (words[i] != 1)
      return 0;
  return 1;
}
#endif

// Q12 coordinates with division toward zero. After an iteration from
// |z| <= 2, |z*z + c| < 7 so the shader can safely square in signed i32.
static uint32_t escape(uint32_t index) {
  int64_t a = (int)(index % WIDTH) * 24 - 8192;
  int64_t b = (int)(index / WIDTH) * 24 - 4608;
  int64_t x = 0, y = 0;
  uint32_t n = 0;
  while (n < 128 && x * x + y * y <= 4 * SCALE * SCALE) {
    int64_t next = a + (x * x - y * y) / SCALE;
    y = b + 2 * x * y / SCALE;
    x = next;
    ++n;
  }
  return n;
}

uint32_t pool_shader_probe(uint32_t lane, uint32_t *word) {
  *word = lane;
  return escape(lane);
}

uint32_t pool_transform(uint32_t offload, uint32_t index) {
  return offload ? index : escape(index);
}

static uint32_t reference[COUNT];
int pool_verify(enum pool_stage stage, const uint32_t *input, uint32_t offset,
                const uint32_t *tile, uint32_t count) {
  (void)stage;
  (void)input;
  for (uint32_t j = 0; j < count; j++)
    if (tile[j] != reference[offset + j])
      return 0;
  return 1;
}

#if defined(CM5_ARM_PUBLISH) || defined(CM5_FIELD_RECOVERY)
#include <stdlib.h>
static const uint32_t *pending;
static void check_pending(void) {
  if (!pending)
    return;
  for (unsigned i = 0; i < COUNT; ++i)
    if (pending[i] != UINT32_MAX)
      return;
  printf("CM5_UNTOUCHED %u\n", (unsigned)COUNT);
}
#endif

int pool_main(void) {
  static uint32_t offload[COUNT], result[COUNT];
  for (unsigned i = 0; i < COUNT; i++) {
    reference[i] = escape(i);
    offload[i] = 1;
  }
  if (reference[0] != 1 || reference[192 * WIDTH] != 128 ||
      reference[192 * WIDTH + 341] != 128)
    return 1;
  for (unsigned gpu = 0; gpu < 2; gpu++) {
#if defined(CM5_ARM_PUBLISH) || defined(CM5_FIELD_RECOVERY)
    // Both maps have identical pixels, so poison the previous CPU output.
    if (gpu) {
      for (unsigned i = 0; i < COUNT; ++i)
        result[i] = UINT32_MAX;
      pending = result;
      if (atexit(check_pending))
        return 1;
    }
#endif
    pool_map(gpu ? CPU_THEN_COMPUTE : CPU_ONLY, gpu ? offload : NULL, result,
             COUNT);
#if defined(CM5_ARM_PUBLISH) || defined(CM5_FIELD_RECOVERY)
    pending = NULL;
#endif
    unsigned errors = 0, capped = 0;
    for (unsigned i = 0; i < COUNT; i++) {
      errors += result[i] != reference[i];
      capped += result[i] == 128;
    }
    printf("{\"field\":\"mandelbrot\",\"stage\":\"%s\",\"pixels\":%u,"
           "\"capped\":%u,\"errors\":%u,\"verified\":%s}\n",
           gpu ? "compute" : "cpu", (unsigned)COUNT, capped, errors,
           errors ? "false" : "true");
    if (errors)
      return 1;
  }
  return 0;
}
