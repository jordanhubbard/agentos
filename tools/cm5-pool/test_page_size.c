// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "pool.h"
#include "worker.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>

uint32_t pool_transform(uint32_t word, uint32_t index) {
  return word + index + 1;
}

// This code runs after the real launcher's exec, before compute_tile closes
// the descriptor. A successful truncate invalidates the supervisor's mapping.
static int challenge(void) {
  if (!ftruncate(WORK_FD, 0)) {
    fprintf(stderr, "child truncated the work page before mapping\n");
    return 0;
  }
  assert(errno == EPERM);
  assert(ftruncate(WORK_FD, sizeof(struct work_page) + 1) == -1 &&
         errno == EPERM);
  assert(fcntl(WORK_FD, F_ADD_SEALS, F_SEAL_FUTURE_WRITE) == -1 &&
         errno == EPERM);
  return compute_tile();
}

// Give the actual consumer a correctly sized page and valid CPU request.
// Only the seals differ. Exercise the rejection path in its own process.
static void consume(int seals, int expected) {
  pid_t parent = getpid(), child = fork();
  assert(child >= 0);
  if (!child) {
    int fd = memfd_create("page-test", MFD_ALLOW_SEALING);
    assert(fd >= 0 && !ftruncate(fd, sizeof(struct work_page)));
    struct work_page *p =
        mmap(NULL, sizeof(*p), PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    assert(p != MAP_FAILED);
    p->supervisor = parent;
    p->stage = CPU_ONLY;
    p->mode = POOL_SOFTWARE;
    p->header[LENGTH] = POOL_CORES;
    assert(!munmap(p, sizeof(*p)));
    assert(!fcntl(fd, F_ADD_SEALS, seals));
    assert(dup2(fd, WORK_FD) == WORK_FD);
    if (fd != WORK_FD)
      close(fd);
    _exit(compute_tile());
  }
  int status;
  assert(waitpid(child, &status, 0) == child);
  assert(WIFEXITED(status) && WEXITSTATUS(status) == expected);
}

int main(int argc, char **argv) {
  if (argc == 2 && !strcmp(argv[1], "--compute"))
    return challenge();
  assert(argc == 1);
  assert(worker_ready(POOL_SOFTWARE, NULL, 0));
  const uint32_t request[HEADER_WORDS] = {[OFFSET] = 5, [LENGTH] = POOL_CORES};
  const uint32_t input[POOL_CORES] = {11, 22, 33, 44};
  struct child tile =
      start_tile(request, CPU_ONLY, input, POOL_SOFTWARE, NULL, 0);
  assert(!collect_tile(tile, 0));
  for (unsigned i = 0; i < POOL_CORES; ++i)
    assert(tile.page->data[i] == input[i] + 6 + i);
  assert(!munmap(tile.page, sizeof(*tile.page)));
  const int all = F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL;
  consume(all, 0);
  consume(0, 3);
  consume(all ^ F_SEAL_GROW, 3);
  consume(all ^ F_SEAL_SHRINK, 3);
  consume(all ^ F_SEAL_SEAL, 3);
  puts("PASS probe and tile resize denied, result writable, missing seals "
       "refused");
  return 0;
}
