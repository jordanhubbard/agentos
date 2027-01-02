// SPDX-License-Identifier: BSD-2-Clause
// Exercise the exact staging code without selecting or opening any device.
#define main writer_main
#include "writer.c"
#undef main
#include <assert.h>
#include <sys/wait.h>

static void reject(int fd, off_t bytes, const char *reason) {
  int p[2], status;
  assert(pipe(p) == 0);
  fflush(NULL);
  pid_t pid = fork();
  assert(pid >= 0);
  if (!pid) {
    close(p[0]);
    assert(dup2(p[1], STDERR_FILENO) >= 0);
    close(p[1]);
    close(unpack(fd, bytes));
    _exit(0);
  }
  close(p[1]);
  char got[256] = {0};
  ssize_t n = read(p[0], got, sizeof(got) - 1);
  close(p[0]);
  assert(waitpid(pid, &status, 0) == pid);
  assert(n > 0 && WIFEXITED(status) && WEXITSTATUS(status) == 1);
  assert(!strcmp(got, reason));
  printf("%s", got);
}

static size_t pack(int fd, const unsigned char *raw, size_t size, int window) {
  ZSTD_CCtx *ctx = ZSTD_createCCtx();
  assert(ctx);
  assert(!ZSTD_isError(ZSTD_CCtx_setParameter(ctx, ZSTD_c_windowLog, window)));
  assert(!ZSTD_isError(ZSTD_CCtx_setParameter(ctx, ZSTD_c_checksumFlag, 1)));
  size_t n = ZSTD_compress2(ctx, block, STEP, raw, size);
  assert(!ZSTD_isError(n));
  assert(ftruncate(fd, 0) == 0 && pwrite(fd, block, n, 0) == (ssize_t)n);
  ZSTD_freeCCtx(ctx);
  return n;
}

// Verify an unsealed source, including zero transitions and the last short
// extent. A later rejection can leave earlier authenticated data in place.
static void raw_changes(unsigned char *raw, size_t size) {
  int in = memfd_create("input", MFD_CLOEXEC);
  int target = memfd_create("target", MFD_CLOEXEC);
  assert(in >= 0 && target >= 0);
  raw[HEAD] = 1;
  assert(pwrite(in, raw, size, 0) == (ssize_t)size);
  unsigned char bytes[32];
  unsigned len;
  char hex[65];
  assert(EVP_Digest(raw, size, bytes, &len, EVP_sha256(), NULL) && len == 32);
  for (unsigned i = 0; i < len; ++i)
    snprintf(hex + 2 * i, 3, "%02x", bytes[i]);
  chunk_hash *index = calloc((size + STEP - 1) / STEP, sizeof *index);
  assert(index);
  digest(in, size, hex, false, index);
  assert(!memcmp(header, raw, HEAD));
  size_t offsets[] = {510, HEAD, STEP, size - 1};
  for (size_t i = 0; i < sizeof offsets / sizeof offsets[0]; ++i) {
    size_t pos = offsets[i];
    unsigned char bad = raw[pos] ? 0 : 1;
    assert(!ftruncate(target, 0) && !ftruncate(target, size));
    assert(pwrite(in, &bad, 1, pos) == 1);
    fflush(NULL);
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
      write_body(in, target, size, index);
      _exit(0);
    }
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) &&
           WEXITSTATUS(status) == 1);
    unsigned char byte;
    read_exact(target, &byte, 1, pos);
    assert(!byte);
    read_exact(target, &byte, 1, HEAD);
    assert(byte == (pos >= STEP ? 1 : 0));
    read_exact(target, &byte, 1, 510);
    assert(!byte);
    assert(pwrite(in, raw + pos, 1, pos) == 1);
  }
  write_body(in, target, size, index);
  digest(target, size, hex, true, NULL);
  free(index);
  close(target);
  close(in);
  puts("PASS raw header, first body, sparse and short final extent checks");
}

int main(void) {
  const size_t size = 66 * STEP + 512;
  unsigned char *raw = calloc(129, STEP);
  int fd = memfd_create("fixture", MFD_CLOEXEC);
  assert(raw && fd >= 0);
  raw[510] = 0x55;
  raw[511] = 0xaa;
  raw[size - 1] = 0x7b;
  size_t n = pack(fd, raw, size, 21);
  int stage = unpack(fd, n);
  int flags = F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_WRITE | F_SEAL_SEAL;
  assert(fcntl(stage, F_GET_SEALS) == flags);
  assert(pwrite(stage, raw, 1, 0) < 0 && ftruncate(stage, 0) < 0);
  struct stat st;
  assert(!fstat(stage, &st) && (size_t)st.st_size == size &&
         st.st_blocks * 512 < 2 * STEP);
  for (size_t pos = 0; pos < size; pos += STEP) {
    size_t len = size - pos < STEP ? size - pos : STEP;
    read_exact(stage, block, len, pos);
    assert(!memcmp(block, raw + pos, len));
  }
  close(stage);
  reject(fd, 0, "Stopped: invalid archive size\n");
  reject(fd, 16 * STEP + 1, "Stopped: invalid archive size\n");
  reject(fd, n - 1, "Stopped: archive grew\n");
  assert(!ftruncate(fd, n - 1));
  reject(fd, n - 1, "Stopped: invalid archive stream\n");
  n = pack(fd, raw, size, 21);
  assert(pwrite(fd, block, n, n) == (ssize_t)n);
  reject(fd, 2 * n, "Stopped: archive extent mismatch\n");
  assert(!ftruncate(fd, n));
  block[n - 1] ^= 1;
  assert(pwrite(fd, block, n, 0) == (ssize_t)n);
  reject(fd, n, "Stopped: invalid archive stream\n");
  reject(fd, pack(fd, raw, size - 1, 21),
         "Stopped: invalid archive geometry\n");
  reject(fd, pack(fd, raw, size, 24), "Stopped: invalid archive stream\n");
  raw_changes(raw, size);
  memset(raw, 1, 129 * STEP);
  reject(fd, pack(fd, raw, 129 * STEP, 21), "Stopped: dense archive refused\n");
  free(raw);
  close(fd);
  puts("PASS sparse extent, seals and bounded single-frame intake");
}
