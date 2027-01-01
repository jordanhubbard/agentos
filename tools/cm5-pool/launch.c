// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "pool.h"
#include "worker.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <sys/prctl.h>
#include <stddef.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/pidfd.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
extern char **environ;
#define REQUIRE(expr)                                                          \
  do {                                                                         \
    if (!(expr)) {                                                             \
      fprintf(stderr, "tile launch failed %s\n", #expr);                       \
      _exit(2);                                                                \
    }                                                                          \
  } while (0)

enum { EXEC_MS = 15000, REAP_MS = 2000 };

// Both MPI and TLS run one supervisor per worker process. An abstract
// bind is atomic, needs no writable lock directory, and has no listener.
// Keep the name independent of job, executable version and credentials.
static int claim = -1;
static pid_t claim_owner;
static uint64_t claim_cookie;

// A fork preserves the socket but not the supervisor. A close followed
// by descriptor reuse preserves the integer but not the bound socket.
static int socket_cookie(int fd, uint64_t *cookie) {
  socklen_t len = sizeof(*cookie);
  return !getsockopt(fd, SOL_SOCKET, SO_COOKIE, cookie, &len) &&
         len == sizeof(*cookie);
}

static int owns_board(void) {
  uint64_t cookie;
  return claim > CLAIM_FD && claim_owner == getpid() &&
         socket_cookie(claim, &cookie) && cookie == claim_cookie;
}

// One supervisor per job. A fork or a new readiness attempt invalidates
// the previous local admission. Keep the exact probed bytes off the wire.
static struct {
  pid_t owner;
  uint64_t generation;
  enum pool_mode mode;
  struct pool_device device;
  uint32_t bytes, shader[16384];
} admission = {.generation = 1}; // Zero is reserved for unbound launches.
_Static_assert(sizeof(admission.shader) == sizeof(((struct work_page *)0)->shader),
               "probe and tile shader capacity must match");
static int claim_board(void) {
  if (claim >= 0)
    return owns_board();
  static const char name[] = "\0agentos.cm5.compute";
  struct sockaddr_un addr = {.sun_family = AF_UNIX};
  memcpy(addr.sun_path, name, sizeof(name) - 1);
#ifdef CM5_POOL_TEST
  // Exercise the coordinator's independent boot-ID check with a second
  // local admission domain. Only the fault-injection binary has this path.
  const char *fault = getenv("CM5_SUPERVISOR_FAULT");
  if (fault && !strcmp(fault, "peer-domain"))
    addr.sun_path[1] = 'X';
#endif
  int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  if (fd < 0)
    return 0;
  if (!bind(fd, (struct sockaddr *)&addr,
            offsetof(struct sockaddr_un, sun_path) + sizeof(name) - 1) &&
      socket_cookie(fd, &claim_cookie)) {
    claim = fcntl(fd, F_DUPFD_CLOEXEC, CLAIM_FD + 1);
    if (claim >= 0)
      claim_owner = getpid();
  }
  close(fd);
  return claim >= 0;
}

static int64_t monotonic_ms(void) {
  struct timespec ts;
  REQUIRE(!clock_gettime(CLOCK_MONOTONIC, &ts));
  return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

// Run only after installing the work and claim descriptors. Either source
// could occupy a closed standard stream. Keep stderr for worker diagnostics.
static int private_streams(void) {
  int fd = open("/dev/null",
                O_RDWR | O_CLOEXEC | O_NOFOLLOW | O_NOCTTY | O_NONBLOCK);
  struct stat st;
  if (fd < 0 || fstat(fd, &st) || !S_ISCHR(st.st_mode) ||
      major(st.st_rdev) != 1 || minor(st.st_rdev) != 3)
    return 0;
  // dup2 onto the same fd preserves CLOEXEC.
  return dup2(fd, STDIN_FILENO) == STDIN_FILENO &&
         dup2(fd, STDOUT_FILENO) == STDOUT_FILENO &&
         !fcntl(STDIN_FILENO, F_SETFD, 0) && !fcntl(STDOUT_FILENO, F_SETFD, 0);
}

static struct child launch(const uint32_t *h, uint32_t stage,
                           const uint32_t *input, enum pool_mode mode,
                           const uint32_t *shader, uint32_t shader_bytes,
                           unsigned probe, int64_t until) {
  REQUIRE(tile_range_valid(h[OFFSET], h[LENGTH]));
  const int hardware = mode == POOL_V3DV;
  const uint64_t generation =
      !probe && (hardware || stage == CPU_THEN_COMPUTE) ? admission.generation : 0;
  if (hardware) {
    REQUIRE(owns_board());
    REQUIRE(probe || (admission.owner == getpid() && admission.mode == mode));
  }
  int fd = memfd_create("cm5-tile", MFD_CLOEXEC | MFD_ALLOW_SEALING);
  REQUIRE(fd >= 0 && ftruncate(fd, sizeof(struct work_page)) == 0);
  REQUIRE(fcntl(fd, F_ADD_SEALS, WORK_PAGE_SEALS) == 0);
  struct work_page *page =
      mmap(NULL, sizeof(*page), PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
  REQUIRE(page != MAP_FAILED);
  page->supervisor = getpid();
  memcpy(page->header, h, sizeof(page->header));
  page->stage = stage;
  page->probe = probe;
  page->mode = mode;
  page->board_cookie = hardware ? claim_cookie : 0;
  if (stage == CPU_THEN_COMPUTE) {
    REQUIRE(shader && shader_bytes >= 20 && shader_bytes <= sizeof(page->shader));
    if (probe || (admission.owner == getpid() && admission.mode == mode &&
                  admission.bytes == shader_bytes &&
                  !memcmp(admission.shader, shader, shader_bytes))) {
      page->shader_bytes = shader_bytes;
      memcpy(page->shader, probe ? shader : admission.shader, shader_bytes);
      if (!probe)
        page->device = admission.device;
    }
#ifdef CM5_POOL_TEST
    const char *inject = getenv("CM5_SUPERVISOR_FAULT");
    if (!probe && inject && !strcmp(inject, "device-change"))
      page->device.device[0] ^= 1;
    if (!probe && inject && !strcmp(inject, "driver-change"))
      page->device.driver[0] ^= 1;
#endif
  }
  if (input)
    memcpy(page->data, input, h[LENGTH] * sizeof(uint32_t));
  // A tile must return the original request, including the admitted device
  // and program. The shared length is untrusted after fork. Readiness probes
  // return a new device and have a separate check in worker_ready().
  uint32_t program_bytes = page->shader_bytes;
  unsigned char *request = NULL;
  if (!probe) {
    request = malloc(offsetof(struct work_page, completed) + program_bytes);
    REQUIRE(request);
    memcpy(request, page, offsetof(struct work_page, completed));
    memcpy(request + offsetof(struct work_page, completed), page->shader,
           program_bytes);
  }
  const pid_t supervisor = getpid();
  char *const args[] = {"cm5-tile", "--compute", NULL};
  // Staging and policy checks may have consumed most of the command.
  // Neither fork nor pidfd setup may renew either clock.
  int64_t started = monotonic_ms();
  REQUIRE(started < until);
  int64_t deadline = started + EXEC_MS;
  if (until < deadline)
    deadline = until;
  // Arm before the loader or OpenMP can stall. Skip library atfork hooks
  // in the threaded supervisor. No allocation, logging or MPI before exec.
  pid_t pid = _Fork();
  REQUIRE(pid >= 0);
  if (!pid) {
    if (prctl(PR_SET_PDEATHSIG, (long)SIGKILL) || getppid() != supervisor ||
        dup2(fd, WORK_FD) < 0 ||
        // dup2(fd, fd) leaves MFD_CLOEXEC in place.
        fcntl(WORK_FD, F_SETFD, 0) ||
        (hardware && dup2(claim, CLAIM_FD) < 0) ||
        !private_streams() ||
        close_range(hardware ? CLAIM_FD + 1 : WORK_FD + 1, ~0U, 0))
      _exit(3);
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) ||
        (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000 >= deadline)
      _exit(3);
    execve("/proc/self/exe", args, environ);
    _exit(3);
  }
  close(fd);
  int pidfd = pidfd_open(pid, 0);
  // Fail closed. The child checks its parent after setting PDEATHSIG.
  // A failed lookup does not authorize signaling a numeric PID.
  REQUIRE(pidfd >= 0);
  return (struct child){.pid = pid,
                        .pidfd = pidfd,
                        .started_ms = started,
                        .request = request,
                        .program_bytes = program_bytes,
                        .generation = generation,
                        .hardware = hardware,
                        .deadline_ms = deadline,
                        .page = page};
}

// One supervisor owns the wait status. A stopped process is not an exit.
// Never renew the absolute deadline on EINTR or on rank zero's WNOHANG polls.
static int exited(struct child child, int64_t until, int nonblocking) {
  struct pollfd p = {.fd = child.pidfd, .events = POLLIN};
  for (;;) {
    int64_t left = until - monotonic_ms();
    if (left <= 0)
      return 0;
    int n = poll(&p, 1, nonblocking ? 0 : (int)left);
    if (n < 0 && errno == EINTR)
      continue;
    REQUIRE(n >= 0);
    if (n) {
      REQUIRE(p.revents & POLLIN);
      return monotonic_ms() < until;
    }
    if (nonblocking)
      return -1;
  }
}

// Negative means still running. Require completion and timely clean exit for
// publication.
int collect_tile(struct child child, int flags) {
  REQUIRE(flags == 0 || flags == WNOHANG);
#ifdef CM5_POOL_TEST
  // Delay observation only. Leave the child, clock and pidfd untouched.
  const char *worker = getenv("CM5_SUPERVISOR_FAULT");
  const char *mpi = getenv("CM5_TILE_FAULT");
  const uint32_t *h = child.page->header;
  bool late = child.page->probe && worker && !strcmp(worker, "late-probe");
  if (!child.page->probe && !h[ATTEMPT]) {
    if (h[MAP] == 5)
      late = (worker && !strcmp(worker, "late-tile") && h[OFFSET] == 8193) ||
             (mpi && !strcmp(mpi, "late") && !h[OFFSET]);
    if (h[MAP] == 2 && h[OFFSET] == 16384)
      late = worker && !strcmp(worker, "late-field");
  }
  if (late && monotonic_ms() < child.deadline_ms) {
    if (flags == WNOHANG)
      return -1;
    struct timespec when = {.tv_sec = child.deadline_ms / 1000,
                            .tv_nsec = child.deadline_ms % 1000 * 1000000};
    int rc;
    do
      rc = clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &when, NULL);
    while (rc == EINTR);
    REQUIRE(rc == 0);
  }
#endif
  int ready = exited(child, child.deadline_ms, flags);
  if (ready < 0)
    return -1;
  if (!ready) {
    REQUIRE(pidfd_send_signal(child.pidfd, SIGKILL, NULL, 0) == 0 ||
            errno == ESRCH);
    REQUIRE(exited(child, monotonic_ms() + REAP_MS, 0) == 1);
  }
  int status;
  pid_t result;
  do
    result = waitpid(child.pid, &status, WNOHANG);
  while (result < 0 && errno == EINTR);
  REQUIRE(result == child.pid);
  close(child.pidfd);
  // Only a timely clean exit can publish. Never inspect or release the
  // snapshot on a pending poll. Compare with the private size even if the
  // worker has changed shader_bytes or marked its tile as a probe.
  int accepted = ready && WIFEXITED(status) && WEXITSTATUS(status) == 0;
  int complete = accepted &&
                 __atomic_load_n(&child.page->completed, __ATOMIC_ACQUIRE) == 1;
  size_t prefix = offsetof(struct work_page, completed);
  int changed = complete && child.request &&
                (memcmp(child.request, child.page, prefix) ||
                 memcmp(child.request + prefix, child.page->shader,
                        child.program_bytes));
  free(child.request);
  if (!ready) {
    fprintf(stderr, "reaped expired %s after %lld ms\n",
            child.page->probe ? "probe" : "tile",
            (long long)(monotonic_ms() - child.started_ms));
    // A zombie can already have a final status when the kill is sent.
    // Never publish that value or report a signal that did not occur.
    if (WIFEXITED(status) && WEXITSTATUS(status) == 0) {
      fprintf(stderr, "discarded late %s\n",
              child.page->probe ? "probe" : "tile");
      return TILE_LATE;
    }
    REQUIRE(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
  }
  if (changed) {
    fprintf(stderr, "tile request changed before reap\n");
    return 1;
  }
  if (accepted && !complete) {
    fprintf(stderr, "incomplete %s exited zero\n",
            child.page->probe ? "probe" : "tile");
    return 1;
  }
  // Check only after a timely, complete result. This also verifies the
  // board claim for a hardware probe before it can install readiness.
  bool superseded = child.generation &&
                    (child.generation != admission.generation ||
                     admission.owner != getpid());
  if (complete && ((child.hardware && !owns_board()) || superseded)) {
    fprintf(stderr, "local admission changed before reap\n");
    return 1;
  }
  return WIFEXITED(status) ? (WEXITSTATUS(status) != 0)
                           : 128 + WTERMSIG(status);
}

struct child start_tile(const uint32_t *h, uint32_t stage,
                        const uint32_t *input, enum pool_mode mode,
                        const uint32_t *shader, uint32_t shader_bytes) {
  return start_tile_until(h, stage, input, mode, shader, shader_bytes, INT64_MAX);
}

struct child start_tile_until(const uint32_t *h, uint32_t stage,
                              const uint32_t *input, enum pool_mode mode,
                              const uint32_t *shader, uint32_t shader_bytes,
                              int64_t until) {
  return launch(h, stage, input, mode, shader, shader_bytes, 0, until);
}

// Exercise the same executable and device setup in a disposable child.
// Only the application's dedicated probe may supply pre-admission vectors.
int worker_ready(enum pool_mode mode, const uint32_t *shader,
                 uint32_t shader_bytes) {
  admission.owner = 0;
  // Never let replacement, including a failed or identical probe,
  // authorize publication from a previous admission. No wraparound.
  REQUIRE(admission.generation != UINT64_MAX);
  ++admission.generation;
  if (mode == POOL_V3DV && !claim_board()) {
    fprintf(stderr, "hardware claim unavailable\n");
    return 0;
  }
  // The completion word and length seals do not freeze mapped bytes.
  // Keep the exact requested program in private storage while owner is
  // invalid. Never install executable input from a returned work page.
  if (shader_bytes) {
    if (!shader || shader_bytes < 20 || shader_bytes > sizeof(admission.shader) ||
        shader_bytes % sizeof(uint32_t))
      return 0;
    memcpy(admission.shader, shader, shader_bytes);
  }
  const uint32_t h[HEADER_WORDS] = {[LENGTH] = POOL_MAX_CHUNK};
  const uint32_t stage = shader_bytes ? CPU_THEN_COMPUTE : CPU_ONLY;
  struct child c = launch(h, stage, NULL, mode, admission.shader, shader_bytes,
                          1, INT64_MAX);
  int status = collect_tile(c, 0);
  if (!status &&
      (c.page->supervisor != (uint32_t)getpid() || c.page->probe != 1 ||
       c.page->mode != (uint32_t)mode || c.page->stage != stage ||
       c.page->board_cookie != (mode == POOL_V3DV ? claim_cookie : 0) ||
       memcmp(c.page->header, h, sizeof(h)) ||
       c.page->shader_bytes != shader_bytes ||
       memcmp(c.page->shader, admission.shader, shader_bytes))) {
    fprintf(stderr, "probe request changed before reap\n");
    status = 1;
  }
  if (!status) {
    admission.mode = mode;
    admission.bytes = shader_bytes;
    if (shader_bytes)
      admission.device = c.page->device;
    admission.owner = getpid();
  }
#ifdef CM5_ARM_VULKAN
  // Report through reap. The readiness verdict above uses observed exit.
  if (shader_bytes && !status)
    fprintf(stderr, "CM5_PROBE_REAP_MS %lld\n",
            (long long)(monotonic_ms() - c.started_ms));
#endif
  REQUIRE(munmap(c.page, sizeof(*c.page)) == 0);
  return status == 0;
}
