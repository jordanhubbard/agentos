// SPDX-License-Identifier: BSD-2-Clause
// Exercise the real disposable worker, without requiring a Vulkan device.
#define _GNU_SOURCE
#include "pool.h"
#include "worker.h"
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>

#define CHECK(x)                                                               \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "failed %s at %d\n", #x, __LINE__);                      \
      exit(1);                                                                 \
    }                                                                          \
  } while (0)

uint32_t pool_transform(uint32_t value, uint32_t index) {
  cpu_set_t mask;
  CHECK(!sched_getaffinity(0, sizeof(mask), &mask));
  CHECK(CPU_COUNT(&mask) == 1);
  int current = sched_getcpu();
  CHECK(current >= 0 && CPU_ISSET(current, &mask));
  return ((uint32_t)current << 8) | (value + index + 1);
}

static int cpu[POOL_CORES];

static void scenario(const char *name, enum pool_mode mode, unsigned count,
                     const char *places, int accepted) {
  cpu_set_t mask;
  CPU_ZERO(&mask);
  for (unsigned i = 0; i < count; i++)
    CPU_SET(cpu[i], &mask);
  CHECK(!sched_setaffinity(0, sizeof(mask), &mask));
  CHECK(!setenv("OMP_PROC_BIND", places ? "close" : "false", 1));
  if (places)
    CHECK(!setenv("OMP_PLACES", places, 1));
  else
    CHECK(!unsetenv("OMP_PLACES"));

  int ready = worker_ready(mode, NULL, 0);
  uint32_t header[HEADER_WORDS] = {[LENGTH] = POOL_CORES * 2};
  struct child c = start_tile(header, CPU_ONLY, NULL, mode, NULL, 0);
  int status = collect_tile(c, 0);
  printf("{\"scenario\":\"%s\",\"ready\":%d,\"collect_status\":%d}\n", name, ready,
         status);
  CHECK(ready == accepted);
  CHECK(status == (accepted ? 0 : 1));
  cpu_set_t observed;
  CPU_ZERO(&observed);
  for (uint32_t i = 0; i < header[LENGTH]; i++) {
    if (!accepted) {
      CHECK(c.page->data[i] == 0);
      continue;
    }
    CHECK((c.page->data[i] & 255) == i + 1);
    unsigned current = c.page->data[i] >> 8;
    CHECK(CPU_ISSET(current, &mask));
    CPU_SET(current, &observed);
  }
  if (accepted)
    CHECK(CPU_EQUAL(&observed, &mask));
  CHECK(!munmap(c.page, sizeof(*c.page)));
}

int main(int argc, char **argv) {
  if (argc == 2 && !strcmp(argv[1], "--compute")) {
    cpu_set_t before, after;
    CHECK(!sched_getaffinity(0, sizeof(before), &before));
    int status = compute_tile();
    CHECK(!sched_getaffinity(0, sizeof(after), &after));
    CHECK(CPU_EQUAL(&before, &after));
    return status;
  }
  _Static_assert(POOL_CORES == 4, "four CPU fixture");
  cpu_set_t allowed;
  CHECK(!sched_getaffinity(0, sizeof(allowed), &allowed));
  CHECK(CPU_COUNT(&allowed) >= POOL_CORES);
  unsigned n = 0;
  for (int i = 0; i < CPU_SETSIZE && n < POOL_CORES; i++)
    if (CPU_ISSET(i, &allowed))
      cpu[n++] = i;
  CHECK(!unsetenv("GOMP_CPU_AFFINITY"));
  CHECK(!setenv("OMP_THREAD_LIMIT", "4", 1));
  CHECK(!setenv("OMP_DYNAMIC", "FALSE", 1));
  scenario("four", POOL_V3DV, 4, NULL, 1);
  scenario("reduced", POOL_V3DV, 3, NULL, 0);
  scenario("one", POOL_V3DV, 1, NULL, 0);
  scenario("software", POOL_SOFTWARE, 1, NULL, 1);
  char places[128];
  snprintf(places, sizeof(places), "{%d},{%d},{%d,%d},{%d}", cpu[0], cpu[0],
           cpu[1], cpu[2], cpu[3]);
  scenario("conflict", POOL_V3DV, 4, places, 0);
  snprintf(places, sizeof(places), "{%d,%d},{%d},{%d},{%d}", cpu[0], cpu[1],
           cpu[0], cpu[2], cpu[3]);
  scenario("overlap", POOL_V3DV, 4, places, 1);
  snprintf(places, sizeof(places), "{%d,%d},{%d,%d},{%d,%d},{%d}", cpu[0],
           cpu[1], cpu[1], cpu[2], cpu[2], cpu[3], cpu[0]);
  scenario("chain", POOL_V3DV, 4, places, 1);
  return 0;
}
