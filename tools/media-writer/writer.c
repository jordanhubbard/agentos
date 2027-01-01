// SPDX-License-Identifier: BSD-2-Clause
// Hosted Linux only. Never search for an output device or accept a partition.
#define _GNU_SOURCE
#include <fcntl.h>
#include <limits.h>
#include <linux/fs.h>
#include <openssl/evp.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <unistd.h>

enum { HEAD = 4096, STEP = 1024 * 1024 };
static unsigned char block[STEP], zeros[STEP], header[HEAD];

static void require(bool ok, const char *message) {
  if (!ok) {
    fprintf(stderr, "Stopped: %s\n", message);
    exit(1);
  }
}

static void read_exact(int fd, void *out, size_t n, off_t pos) {
  require(pread(fd, out, n, pos) == (ssize_t)n, "read failed");
}

static void digest(int fd, uint64_t size, const char *expected, bool staged) {
  EVP_MD_CTX *ctx = EVP_MD_CTX_new();
  unsigned char bytes[32];
  unsigned len;
  char hex[65];
  require(ctx && EVP_DigestInit_ex(ctx, EVP_sha256(), NULL), "digest init");
  for (uint64_t pos = 0; pos < size;) {
    size_t n = size - pos < STEP ? size - pos : STEP;
    read_exact(fd, block, n, pos);
    if (staged && pos == 0) {
      require(!memcmp(block, zeros, HEAD), "header changed");
      memcpy(block, header, HEAD);
    }
    require(EVP_DigestUpdate(ctx, block, n), "digest update");
    pos += n;
  }
  require(EVP_DigestFinal_ex(ctx, bytes, &len) && len == 32, "digest final");
  EVP_MD_CTX_free(ctx);
  for (unsigned i = 0; i < len; ++i)
    snprintf(hex + 2 * i, 3, "%02x", bytes[i]);
  require(!strcmp(hex, expected), "SHA-256 mismatch");
}

// Use the USB device ancestor of the open disk, not an unrelated by-id alias.
static void identify(int fd, uint64_t size, char serial[128]) {
  struct stat st;
  int sector;
  uint64_t bytes;
  require(!fstat(fd, &st) && S_ISBLK(st.st_mode), "expected block device");
  require(!ioctl(fd, BLKSSZGET, &sector) && sector == 512 &&
              !ioctl(fd, BLKGETSIZE64, &bytes) && bytes == size,
          "wrong capacity or sector size");
  char path[PATH_MAX], link[80];
  snprintf(link, sizeof link, "/sys/dev/block/%u:%u", major(st.st_rdev),
           minor(st.st_rdev));
  require(realpath(link, path) != NULL, "sysfs unavailable");
  char *disk = strstr(path, "/block/");
  require(disk && !strchr(disk + 7, '/'), "whole disks only");
  int dir = open(path, O_DIRECTORY | O_RDONLY);
  int rm = openat(dir, "removable", O_RDONLY);
  char value[2];
  require(rm >= 0 && read(rm, value, 2) == 2 && !memcmp(value, "1\n", 2),
          "fixed disk refused");
  close(rm);
  close(dir);
  *disk = 0;
  while (strrchr(path, '/')) {
    dir = open(path, O_DIRECTORY | O_RDONLY);
    if (dir >= 0 && !faccessat(dir, "idVendor", F_OK, 0) &&
        !faccessat(dir, "idProduct", F_OK, 0) &&
        !faccessat(dir, "busnum", F_OK, 0)) {
      require(strstr(path, "/usb") != NULL, "USB only");
      int s = openat(dir, "serial", O_RDONLY);
      ssize_t n = read(s, serial, 128);
      require(n > 1 && n < 128 && serial[n - 1] == '\n', "USB serial required");
      serial[n - 1] = 0;
      require(strspn(serial, "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLM"
                             "NOPQRSTUVWXYZ._-") == (size_t)n - 1,
              "unsupported USB serial");
      close(s);
      close(dir);
      return;
    }
    if (dir >= 0)
      close(dir);
    *strrchr(path, '/') = 0;
  }
  require(false, "USB only");
}

static uint64_t disk_sequence(int fd) {
  uint64_t seq;
  require(!ioctl(fd, BLKGETDISKSEQ, &seq) && seq, "disk sequence unavailable");
  return seq;
}

int main(int argc, char **argv) {
  require(argc == 4, "usage: agentos-write IMAGE.raw TRUSTED_SHA256 /dev/sdX");
  const char *target = argv[3];
  require(strlen(target) == 8 && !strncmp(target, "/dev/sd", 7) &&
              target[7] >= 'a' && target[7] <= 'z',
          "use /dev/sdX");
  int in = open(argv[1], O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
  struct stat st;
  require(in >= 0 && !fstat(in, &st) && S_ISREG(st.st_mode) &&
              st.st_size >= 66 * STEP && st.st_size <= 128LL * 1024 * STEP &&
              !(st.st_size % 512),
          "invalid raw image");
  uint64_t size = st.st_size;
  digest(in, size, argv[2], false);
  read_exact(in, header, HEAD, 0);
  require(header[510] == 0x55 && header[511] == 0xaa,
          "missing partition signature");
  int fd = open(target, O_RDWR | O_EXCL | O_NOFOLLOW | O_NONBLOCK);
  require(fd >= 0, "cannot claim disk exclusively");
  const uint64_t seq = disk_sequence(fd);
  char serial[128], check[128], confirm[160], reply[160];
  identify(fd, size, serial);
  printf("agentOS diagnostic installation\nDisk  %s   USB serial  %s\nBytes  "
         "%llu\nImage SHA-256  %s\n",
         target, serial, (unsigned long long)size, argv[2]);
  snprintf(confirm, sizeof confirm, "WRITE %s\n", serial);
  printf("Entire blank disk will be written. Enter cancels. Type %s", confirm);
  fflush(stdout);
  require(isatty(0) && fgets(reply, sizeof reply, stdin) &&
              !strcmp(reply, confirm),
          "cancelled");
  identify(fd, size, check);
  require(!strcmp(serial, check), "device changed");
  puts("Checking for blank media");
  for (uint64_t pos = 0; pos < size;) {
    size_t n = size - pos < STEP ? size - pos : STEP;
    read_exact(fd, block, n, pos);
    require(!memcmp(zeros, block, n), "nonblank disk");
    pos += n;
  }
  require(seq == disk_sequence(fd), "medium changed before write");
  puts("Writing body. Do not disconnect.");
  for (uint64_t pos = HEAD; pos < size;) {
    size_t n = size - pos < STEP ? size - pos : STEP;
    read_exact(in, block, n, pos);
    if (memcmp(zeros, block, n))
      require(pwrite(fd, block, n, pos) == (ssize_t)n, "body write failed");
    pos += n;
  }
  require(!fsync(fd), "body flush failed");
  require(!ioctl(fd, BLKFLSBUF, 0), "cannot invalidate body buffers");
  digest(fd, size, argv[2], true);
  require(seq == disk_sequence(fd), "medium changed before header");
  require(pwrite(fd, header, HEAD, 0) == HEAD && !fsync(fd),
          "header or flush failed");
  require(!ioctl(fd, BLKFLSBUF, 0), "cannot invalidate disk buffers");
  digest(fd, size, argv[2], false);
  require(seq == disk_sequence(fd), "medium changed during verification");
  require(close(fd) == 0, "close failed");
  puts("Verified full disk SHA-256");
  return 0;
}
