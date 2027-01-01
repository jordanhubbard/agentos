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

static unsigned constant_index(const uint32_t *shader, unsigned bytes) {
  unsigned changed = 0;
  for (unsigned i = 5; i < bytes / 4;) {
    unsigned size = shader[i] >> 16;
    assert(size && size <= bytes / 4 - i);
    if (size == 4 && (shader[i] & 65535) == 43 && shader[i + 3] == 7) {
      assert(!changed);
      changed = i + 3;
    }
    i += size;
  }
  assert(changed);
  return changed;
}

// Keep a second mapping across the real compute path. Corrupt the returned
// page after successful dispatch and completion, before the supervisor reaps.
static int damaged_probe(const char *fault) {
  struct work_page *p = mmap(NULL, sizeof(*p), PROT_READ | PROT_WRITE,
                             MAP_SHARED, WORK_FD, 0);
  assert(p != MAP_FAILED && p->probe);
  assert(compute_tile() == 0 && p->completed == 1);
  if (!strcmp(fault, "shader"))
    p->shader[constant_index(p->shader, p->shader_bytes)] = 8;
  else if (!strcmp(fault, "length"))
    p->shader_bytes = UINT32_MAX;
  else if (!strcmp(fault, "mode"))
    p->mode = POOL_V3DV;
  else if (!strcmp(fault, "stage"))
    p->stage = CPU_ONLY;
  else if (!strcmp(fault, "probe"))
    p->probe = 0;
  else if (!strcmp(fault, "cookie"))
    p->board_cookie ^= 1;
  else if (!strcmp(fault, "supervisor"))
    p->supervisor = 0;
  else {
    assert(!strcmp(fault, "header"));
    p->header[LENGTH]--;
  }
  assert(!munmap(p, sizeof(*p)));
  fprintf(stderr, "injected completed probe change %s\n", fault);
  return 0;
}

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
  if (argc == 2 && !strcmp(argv[1], "--compute") && getenv("CM5_DAMAGED_PROBE"))
    return damaged_probe(getenv("CM5_DAMAGED_PROBE"));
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
  // An identical successful probe must not revive an old dispatch.
  const uint32_t prior[HEADER_WORDS] = {[MAP] = 1, [LENGTH] = 5};
  struct child old =
      start_tile(prior, CPU_THEN_COMPUTE, NULL, POOL_SOFTWARE, shader, bytes);
  siginfo_t info = {0};
  assert(!waitid(P_PID, old.pid, &info, WEXITED | WNOWAIT));
  assert(info.si_code == CLD_EXITED && !info.si_status &&
         __atomic_load_n(&old.page->completed, __ATOMIC_ACQUIRE) == 1);
  for (unsigned i = 0; i < 5; ++i)
    assert(old.page->data[i] == i * 3 + 7);
  assert(worker_ready(POOL_SOFTWARE, shader, bytes));
  int stale = collect_tile(old, 0);
  fprintf(stderr, "replaced Vulkan admission status %d\n", stale);
  assert(stale == 1);
  assert(!munmap(old.page, sizeof(*old.page)));
  tile("fresh after replacement", DISPATCHED);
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
  unsigned changed = constant_index(shader, bytes);
  shader[changed] = 8;
  tile("changed shader", REFUSED);
  shader[changed] = 7;
  tile("restored shader", DISPATCHED);
  const char *faults[] = {"shader", "length", "mode", "stage",
                          "probe", "supervisor", "header", "cookie"};
  for (unsigned i = 0; i < sizeof(faults) / sizeof(faults[0]); ++i) {
    assert(worker_ready(POOL_SOFTWARE, shader, bytes));
    assert(!setenv("CM5_DAMAGED_PROBE", faults[i], 1));
    int accepted = worker_ready(POOL_SOFTWARE, shader, bytes);
    assert(!unsetenv("CM5_DAMAGED_PROBE"));
    fprintf(stderr, "damaged %s admission %d\n", faults[i], accepted);
    if (accepted && !i) {
      shader[changed] = 8;
      struct child c = start_tile(request, CPU_THEN_COMPUTE, NULL,
                                  POOL_SOFTWARE, shader, bytes);
      int result = collect_tile(c, 0);
      fprintf(stderr, "substituted shader status %d word 0 %u\n", result,
              c.page->data[0]);
      assert(!munmap(c.page, sizeof(*c.page)));
    }
    assert(!accepted);
    tile("invalidated", REFUSED);
    shader[changed] = 8;
    tile("substitution", REFUSED);
    shader[changed] = 7;
  }
  assert(worker_ready(POOL_SOFTWARE, shader, bytes));
  tile("recovered", DISPATCHED);
  assert(!worker_ready(POOL_SOFTWARE, NULL, bytes));
  tile("missing shader", REFUSED);
  assert(!worker_ready(POOL_SOFTWARE, shader, 16));
  assert(!worker_ready(POOL_SOFTWARE, shader, bytes - 1));
  assert(!worker_ready(POOL_SOFTWARE, shader, sizeof(shader) + 4));
  assert(worker_ready(POOL_SOFTWARE, shader, bytes));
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
