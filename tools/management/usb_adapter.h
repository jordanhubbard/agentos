// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <err.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <termios.h>
#include <unistd.h>

static void expect(int device, const char *path, const char *value) {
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
static int open_adapter(const char *slot, const char *serial, int access_mode) {
  char tty[32], sys[128];
  snprintf(tty, sizeof tty, "/dev/ttyUSB%c", *slot);
  snprintf(sys, sizeof sys, "/sys/class/tty/ttyUSB%c/device/../..", *slot);
  int device = open(sys, O_DIRECTORY | O_RDONLY);
  if (device < 0)
    err(1, "USB device");
  expect(device, "idVendor", "0403");
  expect(device, "idProduct", "6001");
  expect(device, "serial", serial);
  int fd = open(tty, access_mode | O_NOCTTY | O_NOFOLLOW | O_NONBLOCK);
  if (fd < 0 || ioctl(fd, TIOCEXCL))
    err(1, "%s", tty);
  struct stat before, after;
  if (fstat(device, &before) || stat(sys, &after) ||
      before.st_dev != after.st_dev || before.st_ino != after.st_ino)
    errx(1, "changed USB adapter");
  expect(device, "idVendor", "0403");
  expect(device, "idProduct", "6001");
  expect(device, "serial", serial);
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
  return fd;
}
