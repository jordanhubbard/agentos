// SPDX-License-Identifier: BSD-2-Clause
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
int main(int argc, char **argv) {
  if (argc != 2 || !*argv[1] || strlen(argv[1]) > 64 ||
      strspn(
          argv[1],
          "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_-") !=
          strlen(argv[1]) ||
      isatty(1))
    errx(1, "usage: agentos-debug SERIAL > private.bin");
  alarm(12);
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
