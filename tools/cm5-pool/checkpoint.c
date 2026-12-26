// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "checkpoint.h"
#include "pool.h"
#include <errno.h>
#include <fcntl.h>
#include <openssl/evp.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>

#define REQUIRE(x)                                                             \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "checkpoint rejected %s\n", #x);                         \
      exit(2);                                                                 \
    }                                                                          \
  } while (0)

static int dir = -1;
static unsigned char map_key[32];

void checkpoint_open(const char *path) {
  if (!path)
    return;
  dir = open(path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
  struct stat st;
  REQUIRE(dir >= 0 && !fstat(dir, &st) && st.st_uid == geteuid() &&
          !(st.st_mode & 077));
  REQUIRE(!flock(dir, LOCK_EX | LOCK_NB));
}

static void digest(unsigned char *out, const void *a, size_t na, const void *b,
                   size_t nb, const void *c, size_t nc) {
  EVP_MD_CTX *ctx = EVP_MD_CTX_new();
  REQUIRE(ctx && EVP_DigestInit_ex(ctx, EVP_sha256(), NULL) &&
          EVP_DigestUpdate(ctx, a, na) && EVP_DigestUpdate(ctx, b, nb) &&
          (!nc || EVP_DigestUpdate(ctx, c, nc)) &&
          EVP_DigestFinal_ex(ctx, out, NULL));
  EVP_MD_CTX_free(ctx);
}

static void filename(char *name, const uint32_t *h) {
  snprintf(name, 48, "map-%u-offset-%u.tile", h[MAP], h[OFFSET]);
}

// Attempt numbers and worker identities may change on re-execution.
static void checksum(unsigned char *sum, const uint32_t *h,
                     const uint32_t *words) {
  const uint32_t fields[] = {h[MAP], h[OFFSET], h[LENGTH]};
  digest(sum, map_key, sizeof(map_key), fields, sizeof(fields), words,
         4 * h[LENGTH]);
}

void checkpoint_save(const uint32_t *h, const uint32_t *output) {
  if (dir < 0)
    return;
  char name[48];
  filename(name, h);
  unsigned char sum[32];
  const uint32_t *words = output + h[OFFSET];
#ifdef CM5_POOL_TEST
  // Seed a self-consistent file with an incorrect computation for restart.
  uint32_t bad[4];
  if (getenv("CM5_BAD_CHECKPOINT") && h[MAP] == 1 && !h[OFFSET]) {
    REQUIRE(h[LENGTH] == 4);
    memcpy(bad, words, sizeof(bad));
    bad[3] ^= 1;
    words = bad;
  }
#endif
  checksum(sum, h, words);
  int fd = openat(dir, ".", O_WRONLY | O_TMPFILE | O_CLOEXEC, 0600);
  REQUIRE(fd >= 0);
  FILE *fp = fdopen(fd, "wb");
  REQUIRE(fp && fwrite(sum, 1, sizeof(sum), fp) == sizeof(sum) &&
          fwrite(words, 4, h[LENGTH], fp) == h[LENGTH] && !fflush(fp) &&
          !fsync(fd));
  // Publish the fully synced anonymous inode without replacing a tile.
  char path[64];
  snprintf(path, sizeof(path), "/proc/self/fd/%d", fd);
  REQUIRE(!linkat(AT_FDCWD, path, dir, name, AT_SYMLINK_FOLLOW) &&
          !fsync(dir) && !fclose(fp));
}

void checkpoint_restore(struct work_queue *q, uint32_t stage, uint32_t count,
                        const uint32_t *input, uint32_t *output,
                        const void *profile, size_t profile_bytes) {
  if (dir < 0)
    return;
  const uint32_t fields[] = {1, stage, count, input != NULL};
  digest(map_key, profile, profile_bytes, fields, sizeof(fields), input,
         input ? count * 4 : 0);
  // Compact pending tasks backwards so retries can still append at tail.
  uint32_t *words = malloc(POOL_MAX_CHUNK * sizeof(*words));
  REQUIRE(words);
  uint32_t map = q->tasks[0][MAP];
  q->next = q->tiles;
  for (unsigned i = q->tiles; i-- > 0;) {
    const uint32_t *h = q->tasks[i];
    char name[48];
    filename(name, h);
    int fd = openat(dir, name, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
    if (fd < 0 && errno == ENOENT) {
      if (--q->next != i)
        memcpy(q->tasks[q->next], h, sizeof(q->tasks[i]));
      continue;
    }
    struct stat st;
    unsigned char stored[32], actual[32];
    REQUIRE(fd >= 0 && !fstat(fd, &st) && S_ISREG(st.st_mode) &&
            st.st_size == (off_t)(sizeof(stored) + 4 * h[LENGTH]));
    FILE *fp = fdopen(fd, "rb");
    REQUIRE(fp && fread(stored, 1, sizeof(stored), fp) == sizeof(stored) &&
            fread(words, 4, h[LENGTH], fp) == h[LENGTH] && !fclose(fp));
    checksum(actual, h, words);
    REQUIRE(!memcmp(actual, stored, sizeof(actual)));
    REQUIRE(pool_verify(stage, input, h[OFFSET], words, h[LENGTH]));
    memcpy(output + h[OFFSET], words, h[LENGTH] * sizeof(*words));
  }
  free(words);
  q->done = q->next;
  printf("{\"resume\":%u,\"restored\":%u,\"pending\":%u}\n", map, q->done,
         q->tiles - q->done);
}
