// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#define AOS_USB_CONSOLE
#include "collector.h"
#include <sys/file.h>
// Dedicated Linux management station. Connect only target TX and ground.
#include <err.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <termios.h>
#include <time.h>
#include <unistd.h>

#define DEVICE "/sys/class/tty/ttyUSB0/device/../../"
static void expect(const char *path, const char *value) {
  char buf[256];
  int fd = open(path, O_RDONLY | O_NOFOLLOW);
  if (fd < 0)
    err(1, "%s", path);
  ssize_t n = read(fd, buf, sizeof buf);
  close(fd);
  if (n != (ssize_t)strlen(value) + 1 || buf[n - 1] != '\n' ||
      memcmp(buf, value, n - 1))
    errx(1, "unexpected USB identity: %s", path);
}
static long millis(void) {
  struct timespec ts;
  if (clock_gettime(CLOCK_MONOTONIC, &ts))
    err(1, "clock");
  return ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}
static void monitor_console(int fd) {
  // The caller holds the writer lock. Withdraw the old report before
  // changing the epoch. Never resume from a replaced tty automatically.
  const char *stale[] = {"/run/capture.json", CAPTURE_SOCKET,
                         "/run/target",       "/run/previous",
                         "/run/capture.next", USB_SESSION};
  for (size_t i = 0; i < sizeof stale / sizeof stale[0]; i++)
    if (unlink(stale[i]) && errno != ENOENT)
      err(1, "clear previous session");
  char id[37];
  int random = open("/proc/sys/kernel/random/uuid", O_RDONLY);
  if (random < 0 || read(random, id, sizeof id) != sizeof id || id[36] != '\n')
    errx(1, "no session identity");
  close(random);
  int token = open(USB_SESSION, O_WRONLY | O_CREAT | O_EXCL, 0600);
  if (token < 0 || write(token, id, sizeof id) != sizeof id || close(token))
    err(1, "session");
  uint64_t start = 0;
  size_t used = 0;
  int output = start_segment(0);
  int listener = capture_listener();
  // Detach from Dropbear. A fresh snapshot must still prove liveness.
  if (daemon(0, 0))
    err(1, "detach");
  for (;;) {
    wait_for_input(fd, listener);
    char data[4096];
    ssize_t n = read(fd, data, sizeof data);
    if (n < 0 && (errno == EINTR || errno == EAGAIN))
      continue;
    if (n <= 0)
      errx(1, "console ended");
    append_capture(&output, &start, &used, data, n);
  }
}
int main(int argc, char **argv) {
  int monitor = argc == 3 && !strcmp(argv[2], "--collect");
  if ((!monitor && argc != 2) || !*argv[1] || strlen(argv[1]) > 64 ||
      strspn(
          argv[1],
          "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_-") !=
          strlen(argv[1]) ||
      isatty(1))
    errx(1, "usage: agentos-debug SERIAL [--collect]");
  alarm(12);
  int lock = open("/run/console.lock", O_RDWR | O_CREAT | O_NOFOLLOW, 0600);
  if (lock < 0 || flock(lock, LOCK_EX | LOCK_NB))
    errx(1, "console busy");
  expect(DEVICE "idVendor", "0403");
  expect(DEVICE "idProduct", "6001");
  expect(DEVICE "serial", argv[1]);
  int fd = open("/dev/ttyUSB0", O_RDONLY | O_NOCTTY | O_NOFOLLOW | O_NONBLOCK);
  if (fd < 0 || ioctl(fd, TIOCEXCL))
    err(1, "ttyUSB0");
  expect(DEVICE "idVendor", "0403");
  expect(DEVICE "idProduct", "6001");
  expect(DEVICE "serial", argv[1]);
  struct termios t;
  if (tcgetattr(fd, &t))
    err(1, "getattr");
  cfmakeraw(&t);
  t.c_cflag &= ~(CSTOPB | CRTSCTS);
  t.c_cflag |= CLOCAL | CREAD;
  if (cfsetspeed(&t, B115200) || tcsetattr(fd, TCSANOW, &t) ||
      tcflush(fd, TCIFLUSH))
    err(1, "raw mode");
  if (monitor)
    monitor_console(fd);
  long end = millis() + 5000, remaining;
  size_t total = 0;
  struct pollfd p = {fd, POLLIN, 0};
  fprintf(stderr, "READY\n");
  while ((remaining = end - millis()) > 0) {
    int n = poll(&p, 1, remaining);
    if (n < 0)
      err(1, "poll");
    if (!n)
      break;
    if (p.revents != POLLIN)
      errx(1, "console disconnected");
    char buf[4096];
    ssize_t got = read(fd, buf, sizeof buf);
    if (got <= 0)
      errx(1, "console read failed");
    total += got;
    if (total > 1048576)
      errx(1, "capture overflow");
    if (write(1, buf, got) != got)
      errx(1, "output failure");
  }
  if (!total)
    errx(1, "no console data");
  fprintf(stderr, "captured %zu bytes\n", total);
}
