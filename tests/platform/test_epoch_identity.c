// SPDX-License-Identifier: BSD-2-Clause
// Private disposable NBD exports. Never open a user-supplied data path.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <libnbd.h>
#include <signal.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static char directory[] = "/var/tmp/aos-nbd-XXXXXX";
static pid_t server;
static bool inside;
static void cleanup(void) {
  if (server > 0) {
    kill(server, SIGKILL);
    while (waitpid(server, NULL, 0) < 0 && errno == EINTR) {
    }
    server = 0;
  }
  if (!inside)
    return;
  const char *files[] = {"disk.sock", "owner",      "next",   "gate",
                         "work.raw",  "source.raw", "writer", "other"};
  for (size_t i = 0; i < sizeof files / sizeof *files; i++)
    unlink(files[i]);
  if (chdir("/") || rmdir(directory))
    perror("identity cleanup");
  inside = false;
}
#define CHECK(x)                                                               \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "failure at line %d: %s (errno %d)\n", __LINE__, #x,     \
              errno);                                                          \
      exit(2);                                                                 \
    }                                                                          \
  } while (0)
static int create(const char *name, off_t size, const void *data) {
  int fd = open(name, O_CREAT | O_EXCL | O_RDWR | O_CLOEXEC, 0600);
  CHECK(fd >= 0 && ftruncate(fd, size) == 0);
  if (data)
    CHECK(write(fd, data, size) == size);
  return fd;
}
static struct nbd_handle *client(const char *key) {
  struct nbd_handle *h = nbd_create();
  CHECK(h && !nbd_set_export_name(h, key));
  if (nbd_connect_unix(h, "disk.sock") == 0)
    return h;
  nbd_close(h);
  return NULL;
}
static bool denied(int status) {
  return status == -1 && nbd_get_errno() == EPERM;
}
static bool scenario(const char *plugin, const char *mode, off_t size,
                     bool gate_fault) {
  strcpy(directory, "/var/tmp/aos-nbd-XXXXXX");
  CHECK(mkdtemp(directory) && !chdir(directory));
  inside = true;
  const char *disk =
      mode && !strcmp(mode, "source=yes") ? "source.raw" : "work.raw";
  char first[65] = {0}, second[65] = {0};
  memset(first, 'a', 64);
  memset(second, 'b', 64);
  close(create("owner", 64, first));
  close(create("next", 64, second));
  int64_t pid = getpid();
  close(create("writer", sizeof pid, &pid));
  int gate = create("gate", 0, NULL), backing = create(disk, size, NULL);
  int other = create("other", gate_fault ? 0 : size, NULL);
  char root[128];
  CHECK(snprintf(root, sizeof root, "root=%s", directory) < (int)sizeof root);
  server = fork();
  CHECK(server >= 0);
  if (!server) {
    execlp("nbdkit", "nbdkit", "--foreground", "--exit-with-parent", "-U",
           "disk.sock", plugin, root, mode, (char *)NULL);
    _exit(127);
  }
  struct stat st;
  for (int i = 0; lstat("disk.sock", &st); ++i) {
    CHECK(i < 400 && errno == ENOENT);
    usleep(10000);
  }
  CHECK(S_ISSOCK(st.st_mode));
  // Pinning must precede the first client, even if both names are regular.
  const char *name = gate_fault ? "gate" : disk;
  CHECK(!renameat2(AT_FDCWD, "other", AT_FDCWD, name, RENAME_EXCHANGE));
  struct nbd_handle *early = client(first);
  bool pinned = !early;
  if (early)
    nbd_close(early);
  CHECK(!renameat2(AT_FDCWD, "other", AT_FDCWD, name, RENAME_EXCHANGE));
  struct nbd_handle *old = client(first);
  CHECK(old && nbd_get_size(old) == size);
  char ok[512] = {1}, poison[512] = {2}, tmp[512], zero[512] = {0};
  CHECK(!nbd_pwrite(old, ok, 512, 0, 0) && !nbd_flush(old, 0));
  CHECK(!flock(gate, LOCK_EX) && !rename("next", "owner") &&
        !flock(gate, LOCK_UN));
  CHECK(denied(nbd_pwrite(old, poison, 512, 0, 0)) && !client(first));
  nbd_close(old);
  struct nbd_handle *current = client(second);
  CHECK(current && !nbd_pread(current, tmp, 512, 0, 0) &&
        !memcmp(tmp, ok, 512));
  CHECK(!nbd_pwrite(current, ok, 512, 512, 0) && !nbd_flush(current, 0));
  // Both names remain single-link files of the expected type and size.
  CHECK(!renameat2(AT_FDCWD, "other", AT_FDCWD, gate_fault ? "gate" : disk,
                   RENAME_EXCHANGE));
  bool read_failed = denied(nbd_pread(current, tmp, 512, 0, 0));
  bool write_failed = denied(nbd_pwrite(current, poison, 512, 512, 0));
  bool flush_failed = denied(nbd_flush(current, 0));
  struct nbd_handle *fresh = client(second);
  bool unchanged =
      pread(backing, tmp, 512, 512) == 512 && !memcmp(tmp, ok, 512);
  if (!gate_fault)
    unchanged = unchanged && pread(other, tmp, 512, 512) == 512 &&
                !memcmp(tmp, zero, 512);
  siginfo_t info = {0};
  CHECK(!waitid(P_PID, server, &info, WEXITED | WNOHANG | WNOWAIT) &&
        !info.si_pid);
  bool pass = pinned && read_failed && write_failed && flush_failed && !fresh &&
              unchanged;
  printf("{\"mode\":\"%s\",\"replaced\":\"%s\",\"startup_pinned\":%d,\"read_"
         "denied\":%d,\"write_"
         "denied\":%d,\"flush_denied\":%d,\"open_denied\":%d,\"unchanged\":%d,"
         "\"pass\":%d}\n",
         mode ? mode : "default", gate_fault ? "gate" : disk, pinned,
         read_failed, write_failed, flush_failed, !fresh, unchanged, pass);
  if (fresh)
    nbd_close(fresh);
  nbd_close(current);
  close(gate);
  close(backing);
  close(other);
  cleanup();
  return pass;
}
int main(int argc, char **argv) {
  CHECK(argc == 2 && argv[1][0] == '/' && !atexit(cleanup));
  setbuf(stdout, NULL);
  bool pass = true;
  const char *modes[] = {NULL,
                         "guest=yes",
                         "source=yes",
                         "destination=yes",
                         "efi-bytes=8724152320",
                         "efi-bytes=8725200896"};
  for (unsigned m = 0; m < sizeof modes / sizeof *modes; m++) {
    off_t size = m == 4 ? 8724152320LL : m == 5 ? 8725200896LL : 64 << 20;
    for (int g = 0; g <= 1; g++)
      pass &= scenario(argv[1], modes[m], size, g);
  }
  return !pass;
}
