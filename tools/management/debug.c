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

static int device;

static void expect(const char *path, const char *value) {
  char buf[256];
  int fd = openat(device, path, O_RDONLY | O_NOFOLLOW);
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
static void monitor_console(int fd, const char *serial) {
  // The caller holds the writer lock. Withdraw the old report before
  // changing the epoch. Never resume from a replaced tty automatically.
  const char *stale[] = {USB_SESSION,
                         USB_SERIAL,
                         CAPTURE_PATH("capture.json"),
                         CAPTURE_SOCKET,
                         CAPTURE_PATH("target"),
                         CAPTURE_PATH("previous"),
                         CAPTURE_PATH("capture.next")};
  for (size_t i = 0; i < sizeof stale / sizeof stale[0]; i++)
    if (unlink(stale[i]) && errno != ENOENT)
      err(1, "clear previous session");
  if (serial) {
    int label = open(USB_SERIAL, O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (label < 0 ||
        write(label, serial, strlen(serial)) != (ssize_t)strlen(serial) ||
        close(label))
      err(1, "adapter label");
  }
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
  if (daemon(1, 0))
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
  int monitor = (argc == 3 || argc == 4) && !strcmp(argv[2], "--collect");
  const char *slot = argc == 4 ? argv[3] : "0";
  const char *directory = argc == 4 ? usb_directory(slot) : "/run";
  if ((!monitor && argc != 2) || !directory || !usb_serial_valid(argv[1]) ||
      isatty(1))
    errx(1, "usage: agentos-debug SERIAL [--collect [0|1]]");
  alarm(12);
  // Legacy and explicitly selected slot zero contend for the same tty.
  int lock = open(*slot == '0' ? "/run/console.lock" : "/run/console1.lock",
                  O_RDWR | O_CREAT | O_NOFOLLOW, 0600);
  if (lock < 0 || flock(lock, LOCK_EX | LOCK_NB))
    errx(1, "console busy");
  if (argc == 4 && mkdir(directory, 0700) && errno != EEXIST)
    err(1, "create console directory");
  if (chdir(directory))
    err(1, "enter console directory");
  char tty[32], sys[128];
  snprintf(tty, sizeof tty, "/dev/ttyUSB%c", *slot);
  snprintf(sys, sizeof sys, "/sys/class/tty/ttyUSB%c/device/../..", *slot);
  device = open(sys, O_DIRECTORY | O_RDONLY);
  if (device < 0)
    err(1, "USB device");
  expect("idVendor", "0403");
  expect("idProduct", "6001");
  expect("serial", argv[1]);
  int fd = open(tty, O_RDONLY | O_NOCTTY | O_NOFOLLOW | O_NONBLOCK);
  if (fd < 0 || ioctl(fd, TIOCEXCL))
    err(1, "%s", tty);
  struct stat before, after;
  if (fstat(device, &before) || stat(sys, &after) ||
      before.st_dev != after.st_dev || before.st_ino != after.st_ino)
    errx(1, "changed USB adapter");
  expect("idVendor", "0403");
  expect("idProduct", "6001");
  expect("serial", argv[1]);
  close(device);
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
    monitor_console(fd, argc == 4 ? argv[1] : NULL);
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
