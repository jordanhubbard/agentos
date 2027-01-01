// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "worker.h"
#include <assert.h>
#include <poll.h>
#include <openssl/types.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

enum { DEADLINE = 2000 };
static struct {
  unsigned slot;
} identity = {2};
static int64_t now(void) {
  struct timespec ts;
  assert(!clock_gettime(CLOCK_MONOTONIC, &ts));
  return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}
#define CHECK(x)                                                               \
  do {                                                                         \
    if (!(x))                                                                  \
      exit(2);                                                                 \
  } while (0)
#include "gateway.h"

// Share the caller buffer so even a write followed by exit(2) is observable.
static void trial(unsigned n, const char *tail, int valid) {
  int fd[2];
  assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, fd));
  uint32_t *data =
      mmap(NULL, sizeof(uint32_t) * AOS_LINK_WORDS, PROT_READ | PROT_WRITE,
           MAP_SHARED | MAP_ANONYMOUS, -1, 0);
  assert(data != MAP_FAILED);
  for (unsigned i = 0; i < AOS_LINK_WORDS; i++)
    data[i] = 0x102030; // (48 + 2*32 + 16) / 4 = 0x20
  pid_t pid = fork();
  assert(pid >= 0);
  if (!pid) {
    assert(freopen("/dev/null", "w", stdout));
    assert(freopen("/dev/null", "w", stderr));
    close(fd[0]);
    board_open(fd[1], now() + DEADLINE);
    sequence = 17;
    uint32_t msg[HEADER_WORDS] = {5, 192, n, 0};
    board_tile(msg, data, NULL, now() + (valid < 0 ? 300 : DEADLINE));
    _exit(0);
  }
  close(fd[1]);
  struct aos_link_request req;
  assert(recv(fd[0], &req, sizeof(req), MSG_WAITALL) == sizeof(req));
  assert(req.magic == AOS_LINK_MAGIC && req.sequence == 17 && req.map == 5 &&
         req.offset == 192 && req.count == n && aos_link_input_valid(&req));
  for (unsigned i = 0; i < n; i++)
    assert(req.input[i] == 0x102030);
  char hex[2 * AOS_LINK_WORDS + 1] = {0};
  for (unsigned i = 0; i + 1 < n; i++)
    memcpy(hex + 2 * i, "20", 2);
  assert(dprintf(fd[0], AOS_LINK_RESULT "17 5 192 %s", hex) > 0);
  if (valid < 0) {
    int64_t start = now();
    struct pollfd p = {fd[0], POLLIN, 0};
    int closed = poll(&p, 1, 900);
    fprintf(stderr, "partial reply closed=%d after %lld ms\n", closed,
            (long long)(now() - start));
    if (!closed)
      assert(dprintf(fd[0], "%s\n", tail) > 0);
    assert(closed == 1 && now() - start >= 200);
    assert(recv(fd[0], hex, 1, 0) == 0);
    valid = 0;
  } else {
    assert(dprintf(fd[0], "%s\n", tail) > 0);
    assert(!shutdown(fd[0], SHUT_WR));
  }
  int status;
  assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status));
  assert(WEXITSTATUS(status) == (valid ? 0 : 2));
  for (unsigned i = 0; i < AOS_LINK_WORDS; i++)
    assert(data[i] == (valid && i < n ? 0x20u : 0x102030u));
  assert(!munmap(data, sizeof(uint32_t) * AOS_LINK_WORDS));
  close(fd[0]);
}

static void refused(int finish, int saturated) {
  int fd[2];
  assert(!socketpair(AF_UNIX, SOCK_STREAM, 0, fd));
  if (saturated) {
    char buf[4096] = {0};
    while (send(fd[1], buf, sizeof(buf), MSG_DONTWAIT) > 0) {}
    assert(errno == EAGAIN || errno == EWOULDBLOCK);
  }
  pid_t pid = fork();
  assert(pid >= 0);
  if (!pid) {
    close(fd[0]);
    board_open(fd[1], now() + DEADLINE);
    uint32_t msg[HEADER_WORDS] = {5, 192, 1, 0}, data = 0x102030;
    int64_t until = now() + (saturated ? DEADLINE : 0);
    if (finish)
      board_finish(NULL, until);
    else
      board_tile(msg, &data, NULL, until);
    _exit(0);
  }
  close(fd[1]);
  int64_t start = now();
  int status;
  assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status));
  assert(now() - start < 900);
  assert(WEXITSTATUS(status) == 2);
  if (!saturated) {
    char byte;
    assert(recv(fd[0], &byte, 1, 0) == 0);
  }
  close(fd[0]);
}

int main(void) {
  (void)board_start;
  unsetenv("CM5_CUT_BOARD");
  alarm(10);
  for (int finish = 0; finish <= 1; ++finish) {
    refused(finish, 0);
    refused(finish, 1);
  }
  trial(96, "20", -1);
  for (unsigned n = 1; n <= AOS_LINK_WORDS; n++) {
    trial(n, n % 2 ? "20" : "20\r", 1);
    trial(n, "21", 0);
  }
  trial(96, "2z", 0);
  trial(96, "2", 0);
  trial(96, "2000", 0);
  trial(96, "20\rhidden", 0);
  puts("PASS expired and saturated UART tile and finish writes refused");
  puts("PASS UART lengths 1..96, wrong byte, malformed hex, truncation and "
       "suffixes");
}
