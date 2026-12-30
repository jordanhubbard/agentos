// SPDX-License-Identifier: BSD-2-Clause
#define _POSIX_C_SOURCE 200809L
#include "pool.h"
#include "worker.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>

uint32_t pool_shader_probe(uint32_t lane, uint32_t *word) {
  if (getenv("CM5_TEST_EXIT_ZERO"))
    _exit(0);
  *word = lane + 2;
  return *word * 3 + 7;
}

uint32_t pool_transform(uint32_t word, uint32_t index) {
  if (getenv("CM5_TEST_EXIT_ZERO"))
    _exit(0);
  return word + index;
}

static uint32_t shader[16384];
static uint32_t bytes;

enum result { REFUSED, CPU_DONE, DISPATCHED };
static void tile(const char *name, enum result result) {
  const uint32_t request[HEADER_WORDS] = {[MAP] = 1, [LENGTH] = 5};
  struct child c =
      start_tile(request, CPU_THEN_COMPUTE, NULL, POOL_SOFTWARE, shader, bytes);
  int status = collect_tile(c, 0);
  fprintf(stderr, "%s status %d last word %u\n", name, status, c.page->data[4]);
  assert(status == (result == DISPATCHED ? 0 : 1));
  for (unsigned i = 0; i < 5; i++)
    assert(c.page->data[i] == (result == DISPATCHED ? i * 3 + 7
                               : result == CPU_DONE ? i
                                                    : 0));
  assert(!munmap(c.page, sizeof(*c.page)));
}

int main(int argc, char **argv) {
  if (argc == 2 && !strcmp(argv[1], "--compute"))
    return compute_tile();
  assert(argc == 2);
  FILE *f = fopen(argv[1], "rb");
  assert(f);
  bytes = fread(shader, 1, sizeof(shader), f);
  assert(bytes >= 20 && !(bytes % 4) && feof(f) && !ferror(f));
  assert(!fclose(f));
  // Exit while preparing the probe, before Vulkan runs. For a CPU tile
  // even the untouched input must not be accepted as a completed result.
  assert(!setenv("CM5_TEST_EXIT_ZERO", "1", 1));
  int admitted = worker_ready(POOL_SOFTWARE, shader, bytes);
  const uint32_t request[HEADER_WORDS] = {[MAP] = 1, [LENGTH] = 4};
  struct child early = start_tile(request, CPU_ONLY, NULL, POOL_SOFTWARE, NULL, 0);
  int completed = collect_tile(early, 0);
  fprintf(stderr, "premature exit admitted %d tile status %d\n", admitted,
          completed);
  assert(!munmap(early.page, sizeof(*early.page)));
  assert(!admitted && completed == 1);
  assert(!unsetenv("CM5_TEST_EXIT_ZERO"));
  assert(!unsetenv("CM5_SUPERVISOR_FAULT"));
  tile("unprobed", REFUSED);
  assert(worker_ready(POOL_SOFTWARE, shader, bytes));
  tile("original", DISPATCHED);
  pid_t copy = fork();
  assert(copy >= 0);
  if (!copy) {
    tile("inherited admission", REFUSED);
    _exit(0);
  }
  int status;
  assert(waitpid(copy, &status, 0) == copy);
  assert(WIFEXITED(status) && WEXITSTATUS(status) == 0);
  // Replace the literal 7 in the only matching SPIR-V OpConstant.
  unsigned changed = 0;
  for (unsigned i = 5; i < bytes / 4;) {
    unsigned size = shader[i] >> 16;
    assert(size && size <= bytes / 4 - i);
    if (size == 4 && (shader[i] & 65535) == 43 && shader[i + 3] == 7) {
      assert(!changed);
      changed = i + 3;
      shader[changed] = 8;
    }
    i += size;
  }
  assert(changed);
  tile("changed shader", REFUSED);
  shader[changed] = 7;
  tile("restored shader", DISPATCHED);
  assert(!setenv("CM5_SUPERVISOR_FAULT", "device-change", 1));
  tile("device mismatch", CPU_DONE);
  assert(!setenv("CM5_SUPERVISOR_FAULT", "driver-change", 1));
  tile("driver mismatch", CPU_DONE);
  assert(!setenv("CM5_SUPERVISOR_FAULT", "probe-tail", 1));
  assert(!worker_ready(POOL_SOFTWARE, shader, bytes));
  assert(!unsetenv("CM5_SUPERVISOR_FAULT"));
  tile("failed reprobe", REFUSED);
  assert(worker_ready(POOL_SOFTWARE, shader, bytes));
  tile("fresh probe", DISPATCHED);
  assert(worker_ready(POOL_SOFTWARE, NULL, 0));
  tile("CPU only", REFUSED);
  return 0;
}
