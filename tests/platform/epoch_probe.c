// Controller-side libnbd clients for the private storage epoch scenario.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <libnbd.h>
#include <openssl/evp.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define CHECK(expr)                                                            \
  do {                                                                         \
    if (!(expr)) {                                                             \
      fprintf(stderr, "probe failed at line %d, NBD errno %d\n", __LINE__,     \
              nbd_get_errno());                                                \
      exit(1);                                                                 \
    }                                                                          \
  } while (0)
#define JOURNAL (6u << 20)
static const char *instance;

static struct nbd_handle *connect_epoch(const char *file, int allowed) {
  char grant[65] = {0};
  int fd = open(file, O_RDONLY | O_NOFOLLOW);
  CHECK(fd >= 0 && read(fd, grant, 64) == 64);
  close(fd);
  struct nbd_handle *h = nbd_create();
  CHECK(h && nbd_set_export_name(h, grant) == 0);
  int rc = nbd_connect_unix(h, "disk.sock");
  if (!allowed) {
    CHECK(rc == -1);
    nbd_close(h);
    return NULL;
  }
  CHECK(rc == 0 && nbd_get_size(h) == (64 << 20));
  return h;
}
static void record(struct nbd_handle *h, int n) {
  char data[512] = {0};
  snprintf(data, sizeof data, "%s-log-%d\n", instance, n);
  CHECK(nbd_pwrite(h, data, sizeof data, JOURNAL + (n - 1) * 512, 0) == 0);
  CHECK(nbd_flush(h, 0) == 0);
}
static void buffered(struct nbd_handle *arg) {
  unsigned char poison[512];
  memset(poison, 0xff, sizeof poison);
  CHECK(nbd_pwrite(arg, poison, sizeof poison, JOURNAL + 1024, 0) == -1 &&
        nbd_get_errno() == EPERM);
}
static void disk_digest(struct nbd_handle *next) {
  EVP_MD_CTX *ctx = EVP_MD_CTX_new();
  CHECK(ctx && EVP_DigestInit_ex(ctx, EVP_sha256(), NULL) == 1);
  unsigned char *chunk = malloc(1u << 20), digest[EVP_MAX_MD_SIZE];
  unsigned int len = 0;
  CHECK(chunk);
  for (unsigned i = 0; i < 64; i++) {
    CHECK(nbd_pread(next, chunk, 1u << 20, i << 20, 0) == 0);
    CHECK(EVP_DigestUpdate(ctx, chunk, 1u << 20) == 1);
  }
  free(chunk);
  CHECK(EVP_DigestFinal_ex(ctx, digest, &len) == 1 && len == 32);
  EVP_MD_CTX_free(ctx);
  printf("nbd-sha256=");
  for (unsigned i = 0; i < len; i++)
    printf("%02x", digest[i]);
  puts("");
}
int main(int argc, char **argv) {
  CHECK(argc == 4 && chdir(argv[1]) == 0 && strlen(argv[2]) == 16);
  instance = argv[2];
  const char *mode = argv[3];
  unsigned char poison[512];
  memset(poison, 0xab, sizeof poison);
  if (!strcmp(mode, "readback") || !strcmp(mode, "retired")) {
    bool retired = !strcmp(mode, "retired");
    if (retired)
      connect_epoch("first", 0);
    struct nbd_handle *h = connect_epoch(retired ? "owner" : "first", 1);
    CHECK(nbd_pwrite(h, poison, sizeof poison, 1 << 20, 0) == -1 &&
          nbd_get_errno() == EPERM);
    disk_digest(h);
    nbd_close(h);
  } else if (!strcmp(mode, "retained")) {
    struct nbd_handle *old = connect_epoch("first", 1);
    unsigned char data[512];
    CHECK(nbd_pread(old, data, sizeof data, 1 << 20, 0) == 0);
    int fd = open("retained-ready", O_CREAT | O_EXCL | O_WRONLY, 0600);
    CHECK(fd >= 0);
    close(fd);
    CHECK(getchar() == '!');
    CHECK(nbd_pwrite(old, poison, sizeof poison, 1 << 20, 0) == -1 &&
          nbd_get_errno() == EPERM);
    CHECK(nbd_flush(old, 0) == -1 && nbd_get_errno() == EPERM);
    CHECK(nbd_pread(old, data, sizeof data, 1 << 20, 0) == -1 &&
          nbd_get_errno() == EPERM);
    connect_epoch("first", 0);
    nbd_close(old);
    puts("retained write flush read reconnect denied");
  } else if (!strcmp(mode, "rotate")) {
    struct nbd_handle *old = connect_epoch("first", 1);
    record(old, 1);
    record(old, 2);
    buffered(old);
    CHECK(nbd_pwrite(old, poison, 512, JOURNAL, 0) == -1 &&
          nbd_get_errno() == EPERM);
    CHECK(nbd_flush(old, 0) == -1 && nbd_get_errno() == EPERM);
    CHECK(nbd_pread(old, poison, 512, JOURNAL, 0) == -1 &&
          nbd_get_errno() == EPERM);
    connect_epoch("first", 0);
    nbd_close(old);
    int fd = open("denied", O_CREAT | O_EXCL | O_WRONLY, 0600);
    CHECK(fd >= 0);
    close(fd);
    puts("rotation: buffered write, late write, flush, read and reconnect "
         "refused");
  } else if (!strcmp(mode, "successor")) {
    struct nbd_handle *next = connect_epoch("next", 1);
    record(next, 3);
    int fd = open("release", O_CREAT | O_EXCL | O_WRONLY, 0600);
    CHECK(fd >= 0);
    close(fd);
    for (int i = 0; access("denied", F_OK); i++) {
      CHECK(i < 900);
      usleep(10000);
    }
    record(next, 4);
    nbd_close(next);
    puts("successor: committed before and after stale requests");
  } else if (!strcmp(mode, "invalid")) {
    connect_epoch("next", 0);
    connect_epoch("first", 0);
    puts("invalid: both grants refused");
  } else {
    struct nbd_handle *next = connect_epoch("next", 1);
    connect_epoch("first", 0);
    if (!strcmp(mode, "ack") || !strcmp(mode, "failed-ack")) {
      char data[1024];
      if (!strcmp(mode, "failed-ack")) {
        CHECK(nbd_pread(next, data, sizeof data, JOURNAL, 0) == -1 &&
              nbd_get_errno() == EIO);
        puts("storage read denied");
      } else {
        char expected[1024] = {0};
        for (int n = 1; n <= 2; n++)
          snprintf(expected + 512 * (n - 1), 512, "%s-log-%d\n", instance, n);
        CHECK(nbd_pread(next, data, sizeof data, JOURNAL, 0) == 0 &&
              !memcmp(data, expected, sizeof data));
        memset(expected, 0, sizeof expected);
        snprintf(expected, 512, "%s-3\n", instance);
        CHECK(nbd_pread(next, data, 512, 5u << 20, 0) == 0 &&
              !memcmp(data, expected, 512));
        CHECK(nbd_flush(next, 0) == 0);
        disk_digest(next);
        puts("successor read generation 3 and records 1-2, flushed, old export "
             "refused");
      }
    } else if (!strcmp(mode, "fault")) {
      CHECK(nbd_pwrite(next, poison, 512, JOURNAL, 0) == -1 &&
            nbd_get_errno() == EIO);
      puts("fault: backing write failed");
    } else {
      CHECK(!strcmp(mode, "restart"));
      record(next, 5);
      puts("restart: old grant refused, successor committed");
    }
    nbd_close(next);
  }
  return 0;
}
