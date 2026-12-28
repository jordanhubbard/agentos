// SPDX-License-Identifier: BSD-2-Clause
#define _POSIX_C_SOURCE 200809L
// A MAP_SHARED result outlives MPI_Abort, so the harness can inspect every
// word after rejecting the last tile regardless of completion order.
#include "pool.h"
#include "worker.h"
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>

enum { WORDS = POOL_NODES * POOL_MAX_CHUNK };
static unsigned visits;

uint32_t pool_transform(uint32_t value, uint32_t index) {
  return value + index + 1;
}

uint32_t pool_shader_probe(uint32_t lane, uint32_t *word) {
  *word = lane + 1;
  return *word * 3 + 7;
}

static uint32_t expected(enum pool_stage stage, uint32_t i) {
  return stage == CPU_ONLY ? i + 1 : (i + 1) * 3 + 7;
}

int pool_verify(enum pool_stage stage, const uint32_t *input, uint32_t offset,
                const uint32_t *tile, uint32_t count) {
  if (input || !count || count > WORDS || offset > WORDS - count)
    return 0;
  for (uint32_t i = 0; i < count; ++i)
    if (tile[i] != expected(stage, offset + i))
      return 0;
  if (++visits == POOL_TILES && getenv("CM5_DENY_LAST")) {
    fprintf(stderr, "denied final verified tile %u\n", visits);
    return 0;
  }
  return 1;
}

int pool_main(void) {
  const char *path = getenv("CM5_OUTPUT_FILE");
  size_t bytes = WORDS * sizeof(uint32_t);
  struct stat st;
  int fd = path ? open(path, O_RDWR | O_NOFOLLOW) : -1;
  if (fd < 0 || fstat(fd, &st) || !S_ISREG(st.st_mode) ||
      st.st_size != (off_t)bytes)
    return 1;
  uint32_t *output = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
  close(fd);
  if (output == MAP_FAILED)
    return 1;
  enum pool_stage stage = getenv("CM5_USE_SHADER") ? CPU_THEN_COMPUTE : CPU_ONLY;
  pool_map(stage, NULL, output, WORDS);
  if (visits != POOL_TILES || getenv("CM5_DENY_LAST"))
    return 1;
  for (uint32_t i = 0; i < WORDS; ++i)
    if (output[i] != expected(stage, i))
      return 1;
  if (munmap(output, bytes))
    return 1;
  printf("published %u words after %u checks\n", WORDS, visits);
  return 0;
}
