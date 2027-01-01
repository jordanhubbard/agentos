// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "pool.h"
#include "worker.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

uint32_t pool_transform(uint32_t word, uint32_t index) {
  return word + index + 1;
}

static void exercise(void) {
  assert(worker_ready(POOL_SOFTWARE, NULL, 0));
  const uint32_t h[HEADER_WORDS] = {[LENGTH] = POOL_CORES};
  const uint32_t input[POOL_CORES] = {1, 2, 3, 4};
  struct child tile = start_tile(h, CPU_ONLY, input, POOL_SOFTWARE, NULL, 0);
  assert(!collect_tile(tile, 0));
  for (unsigned i = 0; i < POOL_CORES; i++)
    assert(tile.page->data[i] == 2 * (i + 1));
  assert(!munmap(tile.page, sizeof(*tile.page)));
}

int main(int argc, char **argv) {
  if (argc == 2 && !strcmp(argv[1], "--compute")) {
    char byte;
    ssize_t got = read(0, &byte, 1);
    ssize_t sent = write(1, "X", 1);
    fprintf(stderr, "compute stdin=%zd stdout=%zd\n", got, sent);
    // Finish the real computation even on the vulnerable control.
    int rc = compute_tile();
    if (got < 0 || sent != 1 || (getenv("CM5_EXPECT_EOF") && got))
      return 3;
    return rc;
  }
  assert(argc == 1);
  assert(!unsetenv("CM5_EXPECT_EOF"));
  // Make the test deterministic even if the runner closed stdin or stdout.
  int reserved[2];
  assert(!pipe(reserved));
  int input[2], output[2];
  assert(!pipe(input) && !pipe(output));
  assert(write(input[1], "AB", 2) == 2);
  close(input[1]);
  assert(dup2(input[0], 0) == 0 && dup2(output[1], 1) == 1);
  close(input[0]);
  close(output[1]);
  for (unsigned i = 0; i < 2; i++)
    if (reserved[i] > 1)
      close(reserved[i]);
  exercise();
  close(1);
  char remaining[2], injected[2];
  ssize_t kept = read(0, remaining, 2);
  ssize_t received = read(output[0], injected, 2);
  fprintf(stderr, "supervisor remaining=%zd injected=%zd\n", kept, received);
  if (kept != 2 || memcmp(remaining, "AB", 2) || received != 0)
    return 1;
  close(0);
  close(output[0]);
  assert(!setenv("CM5_EXPECT_EOF", "1", 1));
  // With both streams closed the work memfd may be allocated as fd 0.
  exercise();
  fprintf(stderr, "PASS supervisor streams private and closed streams safe\n");
  return 0;
}
