// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "pool.h"
#include "worker.h"
#include <errno.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>
extern char **environ;
#define REQUIRE(expr)                                                          \
  do {                                                                         \
    if (!(expr)) {                                                             \
      fprintf(stderr, "tile launch failed %s\n", #expr);                       \
      _exit(2);                                                                \
    }                                                                          \
  } while (0)

static struct child launch(const uint32_t *h, uint32_t stage,
                           const uint32_t *input, enum pool_mode mode,
                           const uint32_t *shader, uint32_t shader_bytes,
                           unsigned probe) {
  int fd = memfd_create("cm5-tile", MFD_CLOEXEC);
  REQUIRE(fd >= 0 && ftruncate(fd, sizeof(struct work_page)) == 0);
  struct work_page *page =
      mmap(NULL, sizeof(*page), PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
  REQUIRE(page != MAP_FAILED);
  page->supervisor = getpid();
  memcpy(page->header, h, sizeof(page->header));
  page->stage = stage;
  page->probe = probe;
  page->mode = mode;
  if (stage == CPU_THEN_COMPUTE) {
    page->shader_bytes = shader_bytes;
    memcpy(page->shader, shader, shader_bytes);
  }
  if (input)
    memcpy(page->data, input, h[LENGTH] * sizeof(uint32_t));
  posix_spawn_file_actions_t actions;
  REQUIRE(!posix_spawn_file_actions_init(&actions));
  REQUIRE(!posix_spawn_file_actions_adddup2(&actions, fd, WORK_FD));
  REQUIRE(!posix_spawn_file_actions_addclosefrom_np(&actions, WORK_FD + 1));
  char *const args[] = {"cm5-tile", "--compute", NULL};
  pid_t pid;
  REQUIRE(!posix_spawn(&pid, "/proc/self/exe", &actions, NULL, args, environ));
  posix_spawn_file_actions_destroy(&actions);
  close(fd);
  return (struct child){pid, page};
}

// Negative means still running. Only a clean exit authorizes publication.
int collect_tile(struct child child, int flags) {
  int status;
  pid_t result;
  do
    result = waitpid(child.pid, &status, flags);
  while (result < 0 && errno == EINTR);
  REQUIRE(result >= 0);
  if (!result)
    return -1;
  return WIFEXITED(status) ? (WEXITSTATUS(status) != 0)
                           : 128 + WTERMSIG(status);
}

struct child start_tile(const uint32_t *h, uint32_t stage,
                        const uint32_t *input, enum pool_mode mode,
                        const uint32_t *shader, uint32_t shader_bytes) {
  return launch(h, stage, input, mode, shader, shader_bytes, 0);
}

// Exercise the same executable and device setup in a disposable child.
// Never call application code or submit synthetic inputs to a shader.
int worker_ready(enum pool_mode mode, const uint32_t *shader,
                 uint32_t shader_bytes) {
  uint32_t h[HEADER_WORDS] = {[LENGTH] = POOL_MAX_CHUNK};
  struct child c = launch(h, shader_bytes ? CPU_THEN_COMPUTE : CPU_ONLY, NULL,
                          mode, shader, shader_bytes, 1);
  int status = collect_tile(c, 0);
  REQUIRE(munmap(c.page, sizeof(*c.page)) == 0);
  return status == 0;
}
