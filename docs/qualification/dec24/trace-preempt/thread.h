// SPDX-License-Identifier: BSD-2-Clause
// Linux diagnostic only, in QEMU's vCPU thread. No guest memory reads.
#include <fcntl.h>
#include <sys/resource.h>
#include <sys/syscall.h>
struct counters {
  uint64_t cpu, wait, voluntary, involuntary;
  long tid;
};
static struct counters before;

static struct counters snapshot(void) {
  static int fd = -1;
  if (fd < 0)
    fd = open("/proc/thread-self/schedstat", O_RDONLY | O_CLOEXEC);
  char text[128];
  ssize_t n = pread(fd, text, sizeof(text) - 1, 0);
  if (n <= 0 || n == sizeof(text) - 1)
    REJECT();
  text[n] = 0;
  struct rusage usage;
  unsigned long long wait;
  struct timespec ts;
  if (sscanf(text, "%*s %llu", &wait) != 1 ||
      getrusage(RUSAGE_THREAD, &usage) ||
      clock_gettime(CLOCK_THREAD_CPUTIME_ID, &ts))
    REJECT();
  return (struct counters){(uint64_t)ts.tv_sec * 1000000000u + ts.tv_nsec, wait,
                           usage.ru_nvcsw, usage.ru_nivcsw,
                           syscall(SYS_gettid)};
}

static void host_times(void) {
  struct counters after = snapshot();
  if (after.tid != before.tid || after.cpu < before.cpu ||
      after.wait < before.wait || after.voluntary < before.voluntary ||
      after.involuntary < before.involuntary)
    REJECT();
  if (fprintf(out, "%u,host,%ld,%llu,%llu,%llu,%llu\n", request, after.tid,
              (unsigned long long)(after.cpu - before.cpu),
              (unsigned long long)(after.wait - before.wait),
              (unsigned long long)(after.voluntary - before.voluntary),
              (unsigned long long)(after.involuntary - before.involuntary)) < 0)
    REJECT();
}
