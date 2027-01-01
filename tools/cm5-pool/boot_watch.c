// SPDX-License-Identifier: BSD-2-Clause
// Private Linux TCG lab. Observe only our own unreaped direct child.
// Never open guest memory, the monitor or another process's serial file.
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/pidfd.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

typedef unsigned long long count;
struct thread {
  int tid;
  count cpu, wait, runs;
};
static volatile sig_atomic_t stop;
static void cancel(int sig) { stop = sig; }

static count now(void) {
  struct timespec t;
  if (clock_gettime(CLOCK_MONOTONIC, &t))
    return 0;
  return (count)t.tv_sec * 1000000000 + t.tv_nsec;
}

static bool field(int dir, const char *name, char *buf, size_t n) {
  int fd = openat(dir, name, O_RDONLY | O_CLOEXEC | O_NOFOLLOW);
  if (fd < 0)
    return false;
  ssize_t len = read(fd, buf, n);
  close(fd);
  if (len <= 0 || len == (ssize_t)n || buf[len - 1] != '\n')
    return false;
  buf[len - 1] = 0;
  return true;
}

static int role(int dir, int tid, pid_t pid) {
  if (tid == pid)
    return 0;
  char comm[32];
  if (!field(dir, "comm", comm, sizeof comm))
    return -1;
  if (strlen(comm) == 9 && !strncmp(comm, "CPU ", 4) && comm[4] >= '0' &&
      comm[4] <= '3' && !strcmp(comm + 5, "/TCG"))
    return 1 + comm[4] - '0';
  return -1;
}

static bool snapshot(pid_t pid, struct thread t[5]) {
  char path[64];
  snprintf(path, sizeof path, "/proc/%d/task", pid);
  DIR *dir = opendir(path);
  if (!dir)
    return false;
  bool ok = true;
  struct dirent *ent;
  while ((ent = readdir(dir))) {
    int tid = atoi(ent->d_name);
    if (tid <= 0)
      continue;
    int fd =
        openat(dirfd(dir), ent->d_name, O_DIRECTORY | O_NOFOLLOW | O_RDONLY);
    if (fd < 0)
      continue;
    int i = role(fd, tid, pid);
    if (i >= 0) {
      char buf[128];
      if (t[i].tid || !field(fd, "schedstat", buf, sizeof buf) ||
          sscanf(buf, "%llu %llu %llu", &t[i].cpu, &t[i].wait, &t[i].runs) != 3)
        ok = false;
      t[i].tid = tid;
    }
    close(fd);
  }
  closedir(dir);
  for (int i = 0; i < 5; i++)
    if (!t[i].tid)
      return false;
  return ok;
}

static bool sample(FILE *out, FILE *user, int fd, pid_t pid, int slot,
                   unsigned *rows, struct thread last[5]) {
  struct thread t[5] = {0};
  struct stat a, b, u, v;
  count start = now();
  if (!start || fstat(1, &a) || !S_ISREG(a.st_mode) || (user && fstat(fd, &u)))
    return false;
  // Exclude incomplete sets during thread creation and teardown. The
  // retained intervals have explicit boundaries and may contain gaps.
  if (!snapshot(pid, t))
    return true;
  if (fstat(1, &b) || a.st_size > b.st_size ||
      (user && (fstat(fd, &v) || u.st_size > v.st_size)))
    return false;
  count end = now();
  if (end < start)
    return false;
  for (int i = 0; i < 5; i++)
    if (*rows && (t[i].tid != last[i].tid || t[i].cpu < last[i].cpu ||
                  t[i].wait < last[i].wait || t[i].runs < last[i].runs))
      return false;
  ++*rows;
  for (int j = 0; j <= (user != NULL); ++j) {
    if (j) {
      out = user;
      a = u;
      b = v;
    }
    fprintf(out, "%d %u %llu %llu %lld %lld", slot, *rows, start, end,
            (long long)a.st_size, (long long)b.st_size);
    for (int i = 0; i < 5; i++)
      fprintf(out, " %d %llu %llu %llu", t[i].tid, t[i].cpu, t[i].wait,
              t[i].runs);
    fputc('\n', out);
    if (fflush(out) || ferror(out))
      return false;
  }
  memcpy(last, t, sizeof t);
  return true;
}

int main(int argc, char **argv) {
  if (argc < 4 || strlen(argv[1]) != 1 || !strchr("1356", argv[1][0]))
    return 125;
  FILE *out = fopen(argv[2], "wex");
  if (!out)
    return 125;
  int fd = -1;
  FILE *user = NULL;
  if (!strcmp(argv[3], "--fixture")) {
    struct stat st;
    if (argc < 7 ||
        (fd = open(argv[4], O_RDONLY | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)) <
            0 ||
        fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_size ||
        !(user = fopen(argv[5], "wex")))
      return 125;
  }
  pid_t parent = getpid();
  signal(SIGCHLD, SIG_DFL);
  pid_t pid = fork();
  if (pid < 0)
    return 125;
  if (!pid) {
    if (prctl(PR_SET_PDEATHSIG, SIGKILL) || getppid() != parent)
      _exit(125);
    int at = user ? 6 : 3;
    execvp(argv[at], argv + at);
    _exit(127);
  }
  struct sigaction action = {.sa_handler = cancel};
  sigemptyset(&action.sa_mask);
  struct pollfd p = {.fd = pidfd_open(pid, 0), .events = POLLIN};
  bool ok = p.fd >= 0 && !sigaction(SIGTERM, &action, NULL) &&
            !sigaction(SIGINT, &action, NULL) &&
            !sigaction(SIGHUP, &action, NULL);
  struct thread last[5] = {0};
  unsigned rows = 0;
  while (ok && !stop && rows < 1500) {
    int n = poll(&p, 1, 100);
    if (n > 0 && (p.revents & POLLIN))
      break;
    if (n) {
      ok = false;
      break;
    }
    ok = sample(out, user, fd, pid, argv[1][0] - '0', &rows, last);
  }
  if (rows >= 1500)
    ok = false;
  if (!ok || stop)
    kill(pid, SIGKILL);
  int status;
  pid_t result;
  do
    result = waitpid(pid, &status, 0);
  while (result < 0 && errno == EINTR);
  if (p.fd >= 0)
    close(p.fd);
  if (user && (fclose(user) || close(fd)))
    ok = false;
  if (fclose(out) || result != pid)
    return 125;
  if (stop)
    return 128 + stop;
  if (!ok)
    return 125;
  if (WIFSIGNALED(status))
    return 128 + WTERMSIG(status);
  if (WEXITSTATUS(status))
    return WEXITSTATUS(status);
  return rows >= 2 ? 0 : 125;
}
