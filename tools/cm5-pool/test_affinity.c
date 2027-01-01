// SPDX-License-Identifier: BSD-2-Clause
// Exercise the real disposable worker, without requiring a Vulkan device.
#define _GNU_SOURCE
#include "pool.h"
#include "worker.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sys/pidfd.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define CHECK(x)                                                               \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "failed %s at %d\n", #x, __LINE__);                      \
      exit(1);                                                                 \
    }                                                                          \
  } while (0)

// Only the fixture can displace the inherited descriptor. Keep the
// supervisor's original claim and the descriptor number unchanged.
static void displace_child_claim(const char *phase) {
  const char *fault = getenv("CM5_TEST_CHILD_CLAIM");
  if (!fault || strcmp(fault, phase))
    return;
  int other = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  CHECK(other >= 0 && other != CLAIM_FD);
  CHECK(dup3(other, CLAIM_FD, O_CLOEXEC) == CLAIM_FD);
  close(other);
}

uint32_t pool_transform(uint32_t value, uint32_t index) {
  if (!index)
    displace_child_claim("callback");
  if (getenv("CM5_TEST_HARDWARE"))
    CHECK(fcntl(CLAIM_FD, F_GETFD) == FD_CLOEXEC);
  cpu_set_t mask;
  CHECK(!sched_getaffinity(0, sizeof(mask), &mask));
  CHECK(CPU_COUNT(&mask) == 1);
  int current = sched_getcpu();
  CHECK(current >= 0 && CPU_ISSET(current, &mask));
  return ((uint32_t)current << 8) | (value + index + 1);
}

static int cpu[POOL_CORES];

static void replace_claim(void) {
  int fd;
  for (fd = CLAIM_FD + 1; fd < 1024; ++fd) {
    struct sockaddr_un addr = {0};
    socklen_t len = sizeof(addr);
    if (!getsockname(fd, (struct sockaddr *)&addr, &len) &&
        addr.sun_family == AF_UNIX && !addr.sun_path[0] &&
        !memcmp(addr.sun_path + 1, "agentos.cm5.compute",
                sizeof("agentos.cm5.compute") - 1))
      break;
  }
  CHECK(fd < 1024);
  int other = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  CHECK(other >= 0 && dup3(other, fd, O_CLOEXEC) == fd);
  close(other);
}

// The affinity fixture alone links this fault injector. Perform the real
// reap, then replace the supervisor socket before worker_ready returns.
static int displace;
pid_t __real_waitpid(pid_t, int *, int);
pid_t __wrap_waitpid(pid_t pid, int *status, int flags) {
  pid_t result = __real_waitpid(pid, status, flags);
  if (displace && result > 0) {
    CHECK(result == pid && status && WIFEXITED(*status) && !WEXITSTATUS(*status));
    displace = 0;
    replace_claim();
  }
  return result;
}

static void claim_at_probe(void) {
  pid_t owner = fork();
  CHECK(owner >= 0);
  if (!owner) {
    displace = 1;
    int ready = worker_ready(POOL_V3DV, NULL, 0);
    CHECK(!displace);
    fprintf(stderr, "probe replaced socket ready=%d expected=0\n", ready);
    _exit(ready ? 3 : 0);
  }
  int status;
  CHECK(waitpid(owner, &status, 0) == owner && WIFEXITED(status) &&
        !WEXITSTATUS(status));
}

// Observe the stop in the supervisor. No standard stream crosses exec.
static void stopped_tile(struct child tile) {
  siginfo_t stop = {0};
  CHECK(!waitid(P_PID, tile.pid, &stop, WSTOPPED | WEXITED));
  CHECK(stop.si_pid == tile.pid && stop.si_code == CLD_STOPPED &&
        stop.si_status == SIGSTOP);
  CHECK(collect_tile(tile, WNOHANG) == -1);
}

// Leave an exited tile available for the real collector. Its work must
// have succeeded before any change of admission or board ownership.
static void claim_at_collect(void) {
  const char *cases[] = {"current", "replaced socket", "failed probe",
                         "software probe", "identical probe", "changed cookie"};
  unsigned failures = 0;
  for (unsigned i = 0; i < sizeof(cases) / sizeof(*cases); ++i) {
    pid_t owner = fork();
    CHECK(owner >= 0);
    if (!owner) {
      CHECK(worker_ready(POOL_V3DV, NULL, 0));
      uint32_t h[HEADER_WORDS] = {[LENGTH] = POOL_CORES};
      CHECK(!setenv("CM5_TEST_HOLD_TILE", "1", 1));
      struct child c = start_tile(h, CPU_ONLY, NULL, POOL_V3DV, NULL, 0);
      stopped_tile(c);
      CHECK(!unsetenv("CM5_TEST_HOLD_TILE"));
      CHECK(!pidfd_send_signal(c.pidfd, SIGCONT, NULL, 0));
      siginfo_t info = {0};
      CHECK(!waitid(P_PID, c.pid, &info, WEXITED | WNOWAIT));
      CHECK(info.si_code == CLD_EXITED && !info.si_status &&
            __atomic_load_n(&c.page->completed, __ATOMIC_ACQUIRE) == 1);
      for (unsigned j = 0; j < POOL_CORES; ++j)
        CHECK((c.page->data[j] & 255) == j + 1);
      if (i == 1)
        replace_claim();
      if (i == 2)
        CHECK(!worker_ready(POOL_V3DV, NULL, 20));
      if (i == 3)
        CHECK(worker_ready(POOL_SOFTWARE, NULL, 0));
      if (i == 4)
        CHECK(worker_ready(POOL_V3DV, NULL, 0));
      if (i == 5)
        c.page->board_cookie ^= 1;
      int status = collect_tile(c, WNOHANG);
      CHECK(!munmap(c.page, sizeof(*c.page)));
      fprintf(stderr, "collect %s status=%d expected=%d\n", cases[i], status,
              i != 0);
      _exit(status == (i != 0) ? 0 : 3);
    }
    int status;
    CHECK(waitpid(owner, &status, 0) == owner && WIFEXITED(status));
    failures += WEXITSTATUS(status) != 0;
    CHECK(waitpid(-1, &status, WNOHANG) == -1 && errno == ECHILD);
  }
  CHECK(!failures);
}

// Malformed local headers must fail before copying even one input word.
// A signal from the inaccessible mapping is a test failure.
static void reject_ranges(void) {
  const uint32_t invalid[][HEADER_WORDS] = {
      {[LENGTH] = POOL_CORES - 1},
      {[LENGTH] = POOL_MAX_CHUNK + 1},
      {[LENGTH] = POOL_CORES, [OFFSET] = UINT32_MAX},
      {[LENGTH] = POOL_MAX_CHUNK,
       [OFFSET] = (POOL_NODES - 1) * POOL_MAX_CHUNK + 1}};
  void *guard = mmap(NULL, 4096, PROT_NONE, MAP_ANONYMOUS | MAP_PRIVATE, -1, 0);
  CHECK(guard != MAP_FAILED);
  for (size_t i = 0; i < sizeof(invalid) / sizeof(invalid[0]); ++i) {
    pid_t child = fork();
    CHECK(child >= 0);
    if (!child) {
      start_tile(invalid[i], CPU_ONLY, guard, POOL_SOFTWARE, NULL, 0);
      _exit(3);
    }
    int status;
    CHECK(waitpid(child, &status, 0) == child);
    CHECK(WIFEXITED(status) && WEXITSTATUS(status) == 2);
  }
  CHECK(!munmap(guard, 4096));
  puts("four malformed ranges rejected before input access");
}

// Run before supervisor_loss, with no claim in the test parent. Each
// scenario owns a fresh board reservation and uses real CPU-only tiles.
static void claim_identity(void) {
  CHECK(!prctl(PR_SET_CHILD_SUBREAPER, 1));
  unsigned failures = 0;
  const char *cases[] = {"fork readiness", "fork tile", "replaced-fd readiness",
                         "replaced-fd tile", "failed reprobe", "software reprobe"};
  for (unsigned attempt = 0; attempt < sizeof(cases) / sizeof(cases[0]); ++attempt) {
    pid_t owner = fork();
    CHECK(owner >= 0);
    if (!owner) {
      CHECK(worker_ready(POOL_V3DV, NULL, 0));
      if (attempt < 2) {
        pid_t copy = fork();
        CHECK(copy >= 0);
        if (copy) {
          int status;
          CHECK(waitpid(copy, &status, 0) == copy && WIFEXITED(status));
          CHECK(worker_ready(POOL_V3DV, NULL, 0));
          _exit(WEXITSTATUS(status));
        }
      } else if (attempt < 4) {
        // Substitute a valid but unrelated socket at the same fd number.
        replace_claim();
      } else if (attempt == 4) {
        cpu_set_t saved, single;
        CHECK(!sched_getaffinity(0, sizeof(saved), &saved));
        CPU_ZERO(&single);
        CPU_SET(cpu[0], &single);
        CHECK(!sched_setaffinity(0, sizeof(single), &single));
        CHECK(!worker_ready(POOL_V3DV, NULL, 0));
        CHECK(!sched_setaffinity(0, sizeof(saved), &saved));
      } else {
        CHECK(worker_ready(POOL_SOFTWARE, NULL, 0));
      }
      if (attempt == 0 || attempt == 2)
        _exit(worker_ready(POOL_V3DV, NULL, 0) ? 3 : 0);
      uint32_t h[HEADER_WORDS] = {[LENGTH] = POOL_CORES};
      struct child c = start_tile(h, CPU_ONLY, NULL, POOL_V3DV, NULL, 0);
      int result = collect_tile(c, 0);
      _exit(result ? 4 : 3);
    }
    int status;
    CHECK(waitpid(owner, &status, 0) == owner && WIFEXITED(status));
    int expected = (attempt == 0 || attempt == 2) ? 0 : 2;
    printf("claim %s exit=%d expected=%d\n", cases[attempt],
           WEXITSTATUS(status), expected);
    failures += WEXITSTATUS(status) != expected;
    CHECK(waitpid(-1, &status, WNOHANG) == -1 && errno == ECHILD);
  }
  CHECK(!failures);
}

// Stop the real exec'd tile before compute_tile. The supervisor alone
// reports its child's PID after observing the stop. A failed test closes
// the gate, making the supervisor exit and release any surviving child.
static void supervisor_loss(void) {
  int gate[2], ready[2], status;
  CHECK(!prctl(PR_SET_CHILD_SUBREAPER, 1));
  CHECK(!pipe2(gate, O_CLOEXEC) && !pipe2(ready, O_CLOEXEC));
  pid_t owner = fork();
  CHECK(owner >= 0);
  if (!owner) {
    close(gate[1]);
    close(ready[0]);
    CHECK(worker_ready(POOL_V3DV, NULL, 0));
    CHECK(!setenv("CM5_TEST_HOLD_TILE", "1", 1));
    uint32_t header[HEADER_WORDS] = {[LENGTH] = POOL_CORES};
    struct child tile = start_tile(header, CPU_ONLY, NULL, POOL_V3DV, NULL, 0);
    stopped_tile(tile);
    CHECK(write(ready[1], &tile.pid, sizeof(tile.pid)) == sizeof(tile.pid));
    char byte;
    CHECK(read(gate[0], &byte, 1) == 0);
    _exit(3);
  }
  close(gate[0]);
  close(ready[1]);
  pid_t tile;
  CHECK(read(ready[0], &tile, sizeof(tile)) == sizeof(tile) && tile > 1);
  struct pollfd dead = {.fd = pidfd_open(tile, 0), .events = POLLIN};
  CHECK(dead.fd >= 0);
  CHECK(!worker_ready(POOL_V3DV, NULL, 0));
  close(ready[0]);
  CHECK(!kill(owner, SIGKILL));
  CHECK(waitpid(owner, &status, 0) == owner && WIFSIGNALED(status) &&
        WTERMSIG(status) == SIGKILL);
  int exited = poll(&dead, 1, 2000);
  close(dead.fd);
  close(gate[1]);
  CHECK(waitpid(tile, &status, 0) == tile);
  CHECK(exited == 1 && (dead.revents & POLLIN));
  CHECK(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
  CHECK(worker_ready(POOL_V3DV, NULL, 0));
  puts("{\"scenario\":\"supervisor-loss\",\"passed\":true}");
}

// supervisor_loss has enabled adoption of any orphaned tile. A command
// already out of time must fail before fork, leaving no child to adopt.
static void execution_budget(void) {
  uint32_t header[HEADER_WORDS] = {[LENGTH] = POOL_CORES};
  pid_t owner = fork();
  CHECK(owner >= 0);
  if (!owner) {
    start_tile_until(header, CPU_ONLY, NULL, POOL_SOFTWARE, NULL, 0, 0);
    _exit(1);
  }
  int status;
  CHECK(waitpid(owner, &status, 0) == owner && WIFEXITED(status) &&
        WEXITSTATUS(status) == 2);
  CHECK(waitpid(-1, &status, WNOHANG) == -1 && errno == ECHILD);
  // The software fixture's transform checks for a single allowed CPU.
  cpu_set_t saved, single;
  CHECK(!sched_getaffinity(0, sizeof(saved), &saved));
  CPU_ZERO(&single);
  CPU_SET(cpu[0], &single);
  CHECK(!sched_setaffinity(0, sizeof(single), &single));
  struct timespec ts;
  CHECK(!clock_gettime(CLOCK_MONOTONIC, &ts));
  int64_t until = (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000 + 5000;
  struct child c =
      start_tile_until(header, CPU_ONLY, NULL, POOL_SOFTWARE, NULL, 0, until);
  CHECK(c.deadline_ms == until && c.started_ms < until);
  CHECK(!collect_tile(c, 0));
  CHECK(!munmap(c.page, sizeof(*c.page)));
  CHECK(!sched_setaffinity(0, sizeof(saved), &saved));
  puts("{\"scenario\":\"execution-budget\",\"passed\":true}");
}

static void scenario(const char *name, enum pool_mode mode, unsigned count,
                     const char *places, int accepted) {
  cpu_set_t mask;
  CPU_ZERO(&mask);
  for (unsigned i = 0; i < count; i++)
    CPU_SET(cpu[i], &mask);
  if (!accepted) {
    // Restore admission under a valid mask, then narrow the tile itself.
    // Keep checking independent per-tile affinity enforcement.
    cpu_set_t full;
    CPU_ZERO(&full);
    for (unsigned i = 0; i < POOL_CORES; ++i)
      CPU_SET(cpu[i], &full);
    CHECK(!sched_setaffinity(0, sizeof(full), &full));
    CHECK(!setenv("OMP_PROC_BIND", "false", 1) && !unsetenv("OMP_PLACES"));
    CHECK(worker_ready(mode, NULL, 0));
  }
  CHECK(!sched_setaffinity(0, sizeof(mask), &mask));
  CHECK(!setenv("OMP_PROC_BIND", places ? "close" : "false", 1));
  if (places)
    CHECK(!setenv("OMP_PLACES", places, 1));
  else
    CHECK(!unsetenv("OMP_PLACES"));

  if (mode == POOL_V3DV)
    CHECK(!setenv("CM5_TEST_HARDWARE", "1", 1));
  else
    CHECK(!unsetenv("CM5_TEST_HARDWARE"));
  int ready = accepted ? worker_ready(mode, NULL, 0) : -1;
  uint32_t header[HEADER_WORDS] = {[LENGTH] = POOL_CORES * 2};
  struct child c = start_tile(header, CPU_ONLY, NULL, mode, NULL, 0);
  CHECK(c.deadline_ms - c.started_ms == 15000);
  int status = collect_tile(c, 0);
  if (!accepted)
    ready = worker_ready(mode, NULL, 0);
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

// A failed child-side substitution must not cost the supervisor its
// own admission. No callback before the entry check. A late change
// allows the transform to run but must withhold the completion flag.
static void child_claim(void) {
  const char *cases[] = {"entry", "callback", "current"};
  unsigned failures = 0;
  const uint32_t h[HEADER_WORDS] = {[LENGTH] = POOL_CORES};
  CHECK(!setenv("CM5_TEST_CHILD_CLAIM", "entry", 1));
  int ready = worker_ready(POOL_V3DV, NULL, 0);
  fprintf(stderr, "child claim probe ready=%d expected=0\n", ready);
  failures += ready != 0;
  CHECK(!unsetenv("CM5_TEST_CHILD_CLAIM"));
  CHECK(worker_ready(POOL_V3DV, NULL, 0));
  for (unsigned i = 0; i < 3; i++) {
    CHECK(!setenv("CM5_TEST_CHILD_CLAIM", cases[i], 1));
    struct child c = start_tile(h, CPU_ONLY, NULL, POOL_V3DV, NULL, 0);
    int status = collect_tile(c, 0);
    unsigned done = __atomic_load_n(&c.page->completed, __ATOMIC_ACQUIRE);
    unsigned words = 0;
    for (unsigned j = 0; j < POOL_CORES; ++j)
      words += (c.page->data[j] & 255) == j + 1;
    fprintf(stderr, "child claim %s status=%d done=%u words=%u\n",
            cases[i], status, done, words);
    failures += status != (i != 2) || done != (i == 2) ||
                words != (i ? POOL_CORES : 0);
    CHECK(!munmap(c.page, sizeof(*c.page)));
  }
  CHECK(!unsetenv("CM5_TEST_CHILD_CLAIM"));
  CHECK(!failures);
}

int main(int argc, char **argv) {
  if (argc == 2 && !strcmp(argv[1], "--compute")) {
    displace_child_claim("entry");
    if (getenv("CM5_TEST_HOLD_TILE"))
      CHECK(!raise(SIGSTOP));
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
  CHECK(!unsetenv("CM5_TEST_HOLD_TILE"));
  CHECK(!setenv("OMP_PROC_BIND", "false", 1));
  CHECK(!unsetenv("OMP_PLACES"));
  CHECK(!unsetenv("CM5_TEST_CHILD_CLAIM"));
  CHECK(!unsetenv("CM5_TEST_HARDWARE"));
  reject_ranges();
  claim_identity();
  claim_at_collect();
  claim_at_probe();
  supervisor_loss();
  child_claim();
  execution_budget();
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
