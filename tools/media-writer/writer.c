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
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/sysmacros.h>
#include <termios.h>
#include <unistd.h>
#include <zstd.h>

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

#ifndef AOS_READBACK
// Keep only nonzero MiB extents. The input is one complete frame with a
// declared size. No target is opened until the sealed raw image hashes.
static int unpack(int input, off_t bytes) {
  require(bytes > 0 && bytes <= 16 * STEP, "invalid archive size");
  unsigned char *packed = malloc(bytes);
  require(packed != NULL, "archive allocation");
  read_exact(input, packed, bytes, 0);
  unsigned char extra;
  require(pread(input, &extra, 1, bytes) == 0, "archive grew");
  uint64_t size = ZSTD_getFrameContentSize(packed, bytes);
  require(size >= 66 * STEP && size <= 128ULL * 1024 * STEP && !(size % 512),
          "invalid archive geometry");
  int fd = memfd_create("agentos-raw", MFD_ALLOW_SEALING | MFD_CLOEXEC);
  require(fd >= 0 && !ftruncate(fd, size), "sparse staging unavailable");
  ZSTD_DCtx *ctx = ZSTD_createDCtx();
  require(ctx && !ZSTD_isError(
                     ZSTD_DCtx_setParameter(ctx, ZSTD_d_windowLogMax, 23)),
          "decoder init");
  ZSTD_inBuffer src = {packed, bytes, 0};
  ZSTD_outBuffer dst = {block, STEP, 0};
  uint64_t offset = 0;
  size_t resident = 0;
  for (;;) {
    size_t old_in = src.pos, old_out = dst.pos;
    size_t more = ZSTD_decompressStream(ctx, &dst, &src);
    require(!ZSTD_isError(more) && dst.pos <= size - offset &&
                (!more || src.pos != old_in || dst.pos != old_out),
            "invalid archive stream");
    if (dst.pos == STEP || !more) {
      if (memcmp(block, zeros, dst.pos)) {
        resident += dst.pos;
        require(resident <= 128 * STEP, "dense archive refused");
        require(pwrite(fd, block, dst.pos, offset) == (ssize_t)dst.pos,
                "sparse staging failed");
      }
      offset += dst.pos;
      dst.pos = 0;
    }
    if (!more)
      break;
  }
  require(src.pos == src.size && offset == size, "archive extent mismatch");
  ZSTD_freeDCtx(ctx);
  free(packed);
  require(!fcntl(fd, F_ADD_SEALS,
                 F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_WRITE | F_SEAL_SEAL),
          "cannot seal raw image");
  return fd;
}

#endif

typedef unsigned char chunk_hash[32];

static void hash_chunk(size_t n, chunk_hash out) {
  unsigned len;
  require(EVP_Digest(block, n, out, &len, EVP_sha256(), NULL) && len == 32,
          "chunk digest failed");
}

// Index exactly the bytes that enter the trusted whole-image check.
// Raw files may change while the operator reviews the target.
static void digest(int fd, uint64_t size, const char *expected, bool staged,
                   chunk_hash *index) {
  EVP_MD_CTX *ctx = EVP_MD_CTX_new();
  unsigned char bytes[32];
  unsigned len;
  char hex[65];
  require(ctx && EVP_DigestInit_ex(ctx, EVP_sha256(), NULL), "digest init");
  for (uint64_t pos = 0; pos < size;) {
    size_t n = size - pos < STEP ? size - pos : STEP;
    read_exact(fd, block, n, pos);
    if (index) {
      hash_chunk(n, index[pos / STEP]);
      if (!pos)
        memcpy(header, block, HEAD);
    }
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

#ifndef AOS_READBACK
static void write_body(int in, int fd, uint64_t size, chunk_hash *index) {
  for (uint64_t pos = 0; pos < size;) {
    size_t n = size - pos < STEP ? size - pos : STEP;
    read_exact(in, block, n, pos);
    if (index) {
      chunk_hash actual;
      hash_chunk(n, actual);
      require(!memcmp(actual, index[pos / STEP], sizeof actual),
              "raw image changed");
    }
    // Only submit bytes from the checked buffer. Publish the header last.
    size_t skip = pos ? 0 : HEAD;
    if (memcmp(zeros, block + skip, n - skip))
      require(pwrite(fd, block + skip, n - skip, pos + skip) == (ssize_t)(n - skip),
              "body write failed");
    pos += n;
  }
}
#endif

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

static void whole_path(const char *target) {
  require(strlen(target) == 8 && !strncmp(target, "/dev/sd", 7) &&
              target[7] >= 'a' && target[7] <= 'z',
          "use /dev/sdX");
}

static void match_number(uint64_t value, const char *expected, const char *why) {
  char buf[32];
  snprintf(buf, sizeof buf, "%llu", (unsigned long long)value);
  require(!strcmp(buf, expected), why);
}

// Revalidate the menu's sysfs readings against a read-only descriptor.
// A listing makes no blankness claim and grants no write authority.
static int inspect(const char *target, const char *expected, const char *bytes) {
  whole_path(target);
  int fd = open(target, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
  require(fd >= 0, "cannot inspect disk");
  uint64_t seq = disk_sequence(fd), size;
  match_number(seq, expected, "disk changed since listing");
  int ro = 1;
  require(!ioctl(fd, BLKGETSIZE64, &size) && size && !ioctl(fd, BLKROGET, &ro),
          "disk information unavailable");
  match_number(size, bytes, "capacity changed since listing");
  char serial[128];
  identify(fd, size, serial);
  require(disk_sequence(fd) == seq && !close(fd), "disk changed during scan");
  printf("  %s  %s bytes  USB %s  seq %s%s\n", target, bytes, serial, expected,
         ro ? "  read-only" : "");
  return ro ? 2 : 0;
}

int main(int argc, char **argv) {
  if (argc == 5 && !strcmp(argv[1], "--inspect"))
    return inspect(argv[2], argv[3], argv[4]);
#ifdef AOS_READBACK
  // Require a new inventory after reconnection. Never accept writer syntax.
  require(argc == 6, "usage: agentos-readback /dev/sdX SERIAL SEQUENCE BYTES SHA256");
  whole_path(argv[1]);
  require(strlen(argv[5]) == 64 && strspn(argv[5], "0123456789abcdef") == 64,
          "invalid SHA-256");
  int fd = open(argv[1], O_RDONLY | O_EXCL | O_NOFOLLOW | O_NONBLOCK);
  require(fd >= 0, "cannot claim disk for readback");
  uint64_t seq = disk_sequence(fd), size;
  match_number(seq, argv[3], "disk changed since listing");
  require(!ioctl(fd, BLKGETSIZE64, &size) && size >= 66 * STEP &&
              size <= 128ULL * 1024 * STEP && !(size % 512),
          "invalid disk size");
  match_number(size, argv[4], "wrong capacity");
  char serial[128];
  identify(fd, size, serial);
  require(!strcmp(serial, argv[2]), "wrong USB serial");
  digest(fd, size, argv[5], false, NULL);
  identify(fd, size, serial);
  require(!strcmp(serial, argv[2]) && disk_sequence(fd) == seq && !close(fd),
          "disk changed during readback");
  require(printf("Verified read-only %s USB %s seq %s bytes %s SHA-256 %s\n",
                 argv[1], serial, argv[3], argv[4], argv[5]) > 0 &&
              !fflush(stdout) && !ferror(stdout),
          "readback receipt unavailable");
  return 0;
#else
  const char *selected = NULL;
  if (argc == 6 && !strcmp(argv[1], "--zstd-selected")) {
    selected = argv[2];
    argv += 2;
    argc -= 2;
  }
  bool compressed = argc == 5 && !strcmp(argv[1], "--zstd");
  if (compressed) {
    argv++;
    argc--;
  }
  require(argc == 4,
          "usage: agentos-write [--zstd] IMAGE TRUSTED_RAW_SHA256 /dev/sdX");
  const char *target = argv[3];
  whole_path(target);
  int in = open(argv[1], O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
  struct stat st;
  if (compressed || selected) {
    require(in >= 0 && !fstat(in, &st) && S_ISREG(st.st_mode),
            "invalid archive file");
    int raw = unpack(in, st.st_size);
    close(in);
    in = raw;
  }
  require(in >= 0 && !fstat(in, &st) && S_ISREG(st.st_mode) &&
              st.st_size >= 66 * STEP && st.st_size <= 128LL * 1024 * STEP &&
              !(st.st_size % 512),
          "invalid raw image");
  uint64_t size = st.st_size;
  chunk_hash *index = NULL;
  if (compressed || selected) {
    // unpack sealed this descriptor against changes before returning.
    read_exact(in, header, HEAD, 0);
  } else {
    index = calloc((size + STEP - 1) / STEP, sizeof *index);
    require(index != NULL, "raw index allocation");
  }
  digest(in, size, argv[2], false, index);
  require(header[510] == 0x55 && header[511] == 0xaa,
          "missing partition signature");
  int fd = open(target, O_RDWR | O_EXCL | O_NOFOLLOW | O_NONBLOCK);
  require(fd >= 0, "cannot claim disk exclusively");
  const uint64_t seq = disk_sequence(fd);
  if (selected)
    match_number(seq, selected, "disk changed since listing");
  char serial[128], check[128], confirm[160], reply[160];
  identify(fd, size, serial);
  printf("agentOS diagnostic installation\nDisk  %s   USB serial  %s\nBytes  "
         "%llu\nImage SHA-256  %s\n",
         target, serial, (unsigned long long)size, argv[2]);
  // The caller may have pasted the path and an entire confirmation at once.
  // Drop input already queued on this tty before soliciting the decision.
  require(!fflush(stdout) && !ferror(stdout) && isatty(0) &&
              !tcflush(STDIN_FILENO, TCIFLUSH),
          "cannot prepare confirmation");
  // Resolve console aliases and compare the underlying Linux tty devices.
  // A successful flush alone also accepts a hidden file or another terminal.
  unsigned int input_dev, output_dev;
  require(!ioctl(STDIN_FILENO, TIOCGDEV, &input_dev) &&
              !ioctl(STDOUT_FILENO, TIOCGDEV, &output_dev) &&
              input_dev == output_dev,
          "confirmation requires one terminal");
  snprintf(confirm, sizeof confirm, "WRITE %s\n", serial);
  printf("Entire blank disk will be written. Enter cancels. Type %s", confirm);
  require(!fflush(stdout) && !ferror(stdout) && fgets(reply, sizeof reply, stdin) &&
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
  write_body(in, fd, size, index);
  free(index);
  require(!fsync(fd), "body flush failed");
  require(!ioctl(fd, BLKFLSBUF, 0), "cannot invalidate body buffers");
  digest(fd, size, argv[2], true, NULL);
  require(seq == disk_sequence(fd), "medium changed before header");
  require(pwrite(fd, header, HEAD, 0) == HEAD && !fsync(fd),
          "header or flush failed");
  require(!ioctl(fd, BLKFLSBUF, 0), "cannot invalidate disk buffers");
  digest(fd, size, argv[2], false, NULL);
  require(seq == disk_sequence(fd), "medium changed during verification");
  require(close(fd) == 0, "close failed");
  puts("Verified full disk SHA-256");
  if (selected)
    printf("You can now remove %s (USB serial %s).\n", target, serial);
  return 0;
#endif
}
