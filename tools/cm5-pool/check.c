// SPDX-License-Identifier: BSD-2-Clause
#include "pool.h"
#include <stdio.h>
#ifdef CM5_POOL_TEST
#include <signal.h>
static uint32_t arena[72];
static const uint32_t *pending;
static unsigned pending_words;
static void check_pending(void) {
  if (!pending)
    return;
  for (unsigned i = 0; i < pending_words; ++i)
    if (pending[i] != UINT32_MAX)
      return;
  fprintf(stderr, "pending map output untouched\n");
}
static void check_unpublished(void) {
  for (unsigned i = 0; i < 24; ++i)
    if (arena[i] != 0)
      return;
  fprintf(stderr, "restore output untouched\n");
}
#endif
#include <stdlib.h>

uint32_t pool_shader_probe(uint32_t lane, uint32_t *word) {
  *word = lane * 0x9e3779b9u + 13u;
  return *word * 3u + 7u;
}

uint32_t pool_transform(uint32_t value, uint32_t index) {
  return (value ^ (index * 65537u)) + 11u;
}

int pool_verify(enum pool_stage stage, const uint32_t *input, uint32_t offset,
                const uint32_t *tile, uint32_t count) {
#ifdef CM5_POOL_TEST
  // Restart visits the tiles backwards. Stop at the last one in map 1.
  static int paused;
  if (!offset && !paused && getenv("CM5_PAUSE_RESTORE")) {
    paused = 1;
    fprintf(stderr, "paused during restored tile verification\n");
    raise(SIGSTOP);
  }
#endif
  for (uint32_t j = 0; j < count; j++) {
    uint32_t i = offset + j;
    uint32_t expected = pool_transform(input ? input[i] : 0, i);
    if (stage == CPU_THEN_COMPUTE)
      expected = expected * 3u + 7u;
    if (tile[j] != expected)
      return 0;
  }
  return 1;
}

int pool_main(void) {
#ifdef CM5_POOL_TEST
  const char *layout = getenv("CM5_BUFFER_SHIFT");
  if (layout) {
    char *end;
    long shift = strtol(layout, &end, 10);
    if (!*layout || *end || shift < -24 || shift > 24)
      return 1;
    uint32_t *in = arena + 24, *out = in + shift;
    if (shift == -24 &&
        atexit(check_unpublished))
      return 1;
    for (unsigned i = 0; i < 24; ++i)
      in[i] = i + 1;
    pool_map(CPU_ONLY, in, out, 24);
    for (unsigned i = 0; i < 24; ++i)
      if (in[i] != i + 1 || out[i] != pool_transform(i + 1, i)) {
        fprintf(stderr, "buffer corruption at word %u\n", i);
        return 1;
      }
    puts("adjacent buffers verified");
    return 0;
  }
#endif
  const uint32_t sizes[] = {24, 196613, 393210};
  for (unsigned j = 0; j < 3; ++j) {
    uint32_t n = sizes[j];
    uint32_t *input = malloc(n * sizeof(*input)),
             *output = malloc(n * sizeof(*output));
    if (!input || !output) {
      free(input);
      free(output);
      return 1;
    }
    for (uint32_t i = 0; i < n; ++i)
      input[i] = 0x9e3779b9u * i + 13u;
#ifdef CM5_POOL_TEST
    if (getenv("CM5_CHANGED_INPUT"))
      input[0] ^= 1;
#endif
    for (unsigned step = 0; step < 3; ++step) {
#ifdef CM5_POOL_TEST
      const char *stop = getenv("CM5_STOP_MAP");
      if ((!j && stop && step + 1 == strtoul(stop, NULL, 10)) ||
          (j == 1 && step == 2 && getenv("CM5_WATCH_REJOIN"))) {
        for (unsigned i = 0; i < n; ++i)
          output[i] = UINT32_MAX;
        pending_words = n;
        pending = output;
        if (atexit(check_pending))
          return 1;
      }
#endif
      pool_map(step == 0 ? CPU_ONLY : CPU_THEN_COMPUTE,
               step == 2 ? NULL : input, output, n);
#ifdef CM5_POOL_TEST
      pending = NULL;
#endif
      if (getenv("CM5_FAULT_RESULT") && step == 1)
        output[n - 1] ^= 1;
      int ok = 1;
      for (uint32_t i = 0; i < n; ++i) {
        uint32_t expected = pool_transform(step == 2 ? 0 : input[i], i);
        if (step)
          expected = expected * 3u + 7u;
        if (output[i] != expected) {
          ok = 0;
          break;
        }
      }
      printf(
          "{\"stage\":\"%s\",\"generated\":%s,\"words\":%u,\"verified\":%s}\n",
          step ? "compute" : "cpu", step == 2 ? "true" : "false", n,
          ok ? "true" : "false");
      if (!ok) {
        free(input);
        free(output);
        return 1;
      }
    }
    free(input);
    free(output);
  }
  return 0;
}
