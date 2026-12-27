// SPDX-License-Identifier: BSD-2-Clause
// Disposable Unix NBD exports under a fresh Make-owned directory.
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
#include <time.h>
#include <unistd.h>

#define CHECK(e)                                                               \
  do {                                                                         \
    if (!(e)) {                                                                \
      fprintf(stderr, "line %d: %s (errno %d)\n", __LINE__, #e, errno);        \
      exit(2);                                                                 \
    }                                                                          \
  } while (0)
enum { SIZE = 64 << 20 };
static pid_t service, provider, survivor;
static const char *late_filter;
static char grant[65];

static void stop(pid_t *pid) {
  if (*pid <= 0)
    return;
  kill(*pid, SIGKILL);
  while (waitpid(*pid, NULL, 0) < 0 && errno == EINTR) {
  }
  *pid = 0;
}
static void cleanup(void) {
  stop(&survivor);
  stop(&provider);
  stop(&service);
}
static int create(const char *name, off_t size) {
  int fd = open(name, O_RDWR | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
  CHECK(fd >= 0 && !ftruncate(fd, size));
  return fd;
}
static void ready(const char *path) {
  struct stat st;
  for (unsigned i = 0; lstat(path, &st); ++i) {
    CHECK(errno == ENOENT && i < 400);
    usleep(10000);
  }
  CHECK(S_ISSOCK(st.st_mode));
}
static void launch_at(pid_t *pid, const char *path, const char *plugin,
                      bool dest, bool fault) {
  *pid = fork();
  CHECK(*pid >= 0);
  if (!*pid) {
    execlp("nbdkit", "nbdkit", "-f", "--exit-with-parent", "-U", path, plugin,
           "root=.", dest ? "destination=yes" : "source=yes",
           fault ? "fault=readonly" : NULL, (char *)NULL);
    _exit(127);
  }
  ready(path);
}
static void launch(const char *plugin, bool dest, bool fault) {
  launch_at(&provider, "disk.sock", plugin, dest, fault);
}
static struct nbd_handle *client_at(const char *path) {
  struct nbd_handle *h = nbd_create();
  CHECK(h && !nbd_set_export_name(h, grant));
  if (!nbd_connect_unix(h, path))
    return h;
  nbd_close(h);
  return NULL;
}
static struct nbd_handle *client(void) { return client_at("disk.sock"); }
static int64_t now_ms(void) {
  struct timespec ts;
  CHECK(!clock_gettime(CLOCK_MONOTONIC, &ts));
  return ts.tv_sec * INT64_C(1000) + ts.tv_nsec / 1000000;
}

static bool scenario(const char *plugin, const char *fallback_plugin,
                     const char *mode, bool dest) {
  CHECK(!mkdir(mode, 0700) && !chdir(mode));
  bool fault = !strcmp(mode, "local"), remote = !strcmp(mode, "remote"),
       cut = !strcmp(mode, "cut"), handshake = !strcmp(mode, "handshake"),
       stalled = handshake || !strcmp(mode, "write"),
       late = !strcmp(mode, "late"), lost = !strncmp(mode, "lost-", 5);
  close(create("gate", 0));
  int owner = create("owner", 64);
  CHECK(write(owner, grant, 64) == 64);
  close(owner);
  int local = create(dest ? "work.raw" : "source.raw", SIZE);
  int backing = create("remote.raw", SIZE);
  const char *lane = dest ? "beta" : "alpha";
  CHECK(!mkdir(lane, 0700));
  const char *socket = dest ? "beta/guest-block" : "alpha/guest-block";
  service = fork();
  CHECK(service >= 0);
  if (!service) {
    const char *file = getenv("NBD_FILE_PLUGIN");
    const char *delay = getenv("NBD_DELAY_FILTER");
    if (lost) {
      if (setenv("AOS_TEST_LOST_ACK", "1", 1))
        _exit(126);
      execlp("nbdkit", "nbdkit", "-f", "--exit-with-parent", "-U", socket,
             "--filter", late_filter, file ? file : "file", "remote.raw",
             (char *)NULL);
      _exit(127);
    }
    if (late) {
      execlp("nbdkit", "nbdkit", "-f", "--exit-with-parent", "-U", socket,
             "--filter", delay ? delay : "delay", "--filter", late_filter,
             file ? file : "file", "remote.raw", "delay-open=2", (char *)NULL);
      _exit(127);
    }
    if (cut) {
      execlp("nbdkit", "nbdkit", "-f", "--exit-with-parent", "-U", socket,
             "--filter", delay ? delay : "delay", file ? file : "file",
             "remote.raw", "delay-write=2", (char *)NULL);
      _exit(127);
    }
    execlp("nbdkit", "nbdkit", "-f", "--exit-with-parent",
           remote ? "-r" : "--threads=2", "-U", socket, file ? file : "file",
           "remote.raw", (char *)NULL);
    _exit(127);
  }
  ready(socket);
  launch(plugin, dest, fault);
  struct nbd_handle *a = client(), *b = client();
  CHECK(a && b);
  char bytes[512] = {1}, buf[512], zero[512] = {0};
  if (dest) {
    CHECK(nbd_pwrite(a, bytes, 512, 0, 0) == -1 && nbd_get_errno() == EPERM);
    CHECK(access("replica.pending", F_OK) && errno == ENOENT);
    int writer = create("writer", 0);
    int64_t pid = getpid();
    CHECK(write(writer, &pid, sizeof pid) == sizeof pid);
    close(writer);
  }
  if (!fault && !remote && !handshake && !late) {
    CHECK(!nbd_pwrite(a, bytes, 512, 0, 0) && !nbd_flush(b, 0));
    CHECK(!nbd_pread(b, buf, 512, 0, 0) && !memcmp(buf, bytes, 512));
    CHECK(pread(backing, buf, 512, 0) == 512 && !memcmp(buf, bytes, 512));
    CHECK(access("replica.pending", F_OK) && errno == ENOENT);
  }
  if (stalled || late) {
    if (stalled) {
      int state;
      CHECK(!kill(service, SIGSTOP));
      CHECK(waitpid(service, &state, WUNTRACED) == service &&
            WIFSTOPPED(state));
    }
    int64_t start = now_ms();
    int64_t cookie = nbd_aio_pwrite(a, bytes, 512, 512, NBD_NULL_COMPLETION, 0);
    CHECK(cookie > 0);
    int result;
    while (!(result = nbd_aio_command_completed(a, cookie))) {
      if (now_ms() - start >= 5000) {
        fprintf(stderr, "%s: no reply within 5 seconds\n", mode);
        CHECK(false);
      }
      CHECK(nbd_poll(a, 50) >= 0);
    }
    int64_t elapsed = now_ms() - start;
    CHECK(result == -1 && nbd_get_errno() == EIO && nbd_aio_is_ready(a));
    CHECK(elapsed >= 2900 && elapsed < 5000);
    int gate = open("gate", O_RDWR);
    CHECK(gate >= 0 && !flock(gate, LOCK_EX | LOCK_NB));
    CHECK(!access("replica.pending", F_OK));
    close(gate);
    CHECK(nbd_flush(b, 0) == -1 && nbd_get_errno() == EIO);
    CHECK(!client());
    if (stalled)
      CHECK(!kill(service, SIGCONT));
    if (late) {
      // Negotiation and the write each take two seconds. They must
      // share one budget. The remote write can finish after EIO.
      CHECK(pread(backing, buf, 512, 512) == 512 && !memcmp(buf, zero, 512));
      do {
        CHECK(now_ms() - start < 7000);
        usleep(10000);
        CHECK(pread(backing, buf, 512, 512) == 512);
      } while (memcmp(buf, bytes, 512));
      printf("{\"mode\":\"late\",\"remote_bytes_seen_ms\":%lld}\n",
             (long long)(now_ms() - start));
    }
    CHECK(pread(local, buf, 512, 512) == 512 && !memcmp(buf, zero, 512));
    printf("{\"mode\":\"%s\",\"reply_ms\":%lld,\"gate_free\":true}\n", mode,
           (long long)elapsed);
  } else if (lost) {
    // A distinct process retains a valid grant across the writer's death.
    // A dead writer socket alone would say nothing about quarantine.
    launch_at(&survivor, "other.sock", plugin, dest, false);
    struct nbd_handle *other = client_at("other.sock");
    CHECK(other && !nbd_flush(other, 0));
    CHECK(!nbd_pread(other, buf, 512, 0, 0) && !memcmp(buf, bytes, 512));
    int gate = open("gate", O_RDWR | O_CLOEXEC), state;
    CHECK(gate >= 0);
    CHECK(nbd_aio_pwrite(a, bytes, 512, 512, NBD_NULL_COMPLETION, 0) > 0);
    for (unsigned i = 0;; ++i) {
      pid_t pid = waitpid(service, &state, WUNTRACED | WNOHANG);
      if (pid == service)
        break;
      CHECK(!pid && i < 200 && !nbd_poll(a, 10));
    }
    CHECK(WIFSTOPPED(state) && WSTOPSIG(state) == SIGSTOP);
    CHECK(!access("replica.pending", F_OK));
    CHECK(pread(backing, buf, 512, 512) == 512 && !memcmp(buf, bytes, 512));
    CHECK(pread(local, buf, 512, 512) == 512 && !memcmp(buf, zero, 512));
    CHECK(flock(gate, LOCK_EX | LOCK_NB) == -1 && errno == EWOULDBLOCK);
    stop(&provider);
    CHECK(!flock(gate, LOCK_EX | LOCK_NB));
    close(gate);
    CHECK(!kill(service, SIGCONT));
    CHECK(waitpid(service, &state, WCONTINUED) == service &&
          WIFCONTINUED(state));
    CHECK(nbd_pread(other, buf, 512, 512, 0) == -1 && nbd_get_errno() == EIO);
    CHECK(nbd_flush(other, 0) == -1 && nbd_get_errno() == EIO);
    CHECK(nbd_pwrite(other, bytes, 512, 1024, 0) == -1 &&
          nbd_get_errno() == EIO);
    CHECK(nbd_aio_is_ready(other) && !client_at("other.sock"));
    CHECK(waitpid(survivor, NULL, WNOHANG) == 0);
    nbd_close(other);
    CHECK(pread(backing, buf, 512, 1024) == 512 && !memcmp(buf, zero, 512));
    CHECK(pread(local, buf, 512, 1024) == 512 && !memcmp(buf, zero, 512));
    printf("{\"mode\":\"%s\",\"remote_changed\":true,\"local_changed\":false,"
           "\"retained_denied\":true,\"fresh_denied\":true,"
           "\"gate_released\":true,\"peer_resumed\":true}\n",
           mode);
  } else if (cut) {
    CHECK(nbd_aio_pwrite(a, bytes, 512, 512, NBD_NULL_COMPLETION, 0) > 0);
    for (unsigned i = 0; access("replica.pending", F_OK); i++)
      CHECK(i < 400 && !nbd_poll(a, 10));
    stop(&provider);
    stop(&service);
    CHECK(pread(local, buf, 512, 512) == 512 && !memcmp(buf, zero, 512));
  } else {
    CHECK(nbd_pwrite(a, bytes, 512, 512, 0) == -1);
    CHECK(pread(local, buf, 512, 512) == 512 && !memcmp(buf, zero, 512));
    CHECK(pread(backing, buf, 512, 512) == 512 &&
          !memcmp(buf, fault ? bytes : zero, 512));
  }
  bool pass = true;
  if (!cut && !lost) {
    bool rd = nbd_pread(b, buf, 512, 512, 0) == -1 && nbd_get_errno() == EIO;
    bool flush = nbd_flush(b, 0) == -1 && nbd_get_errno() == EIO;
    bool wr =
        nbd_pwrite(b, bytes, 512, 1024, 0) == -1 && nbd_get_errno() == EIO;
    struct nbd_handle *fresh = client();
    CHECK(waitpid(provider, NULL, WNOHANG) == 0 && nbd_aio_is_ready(b));
    bool unchanged =
        pread(backing, buf, 512, 1024) == 512 && !memcmp(buf, zero, 512);
    printf("{\"mode\":\"%s\",\"read_denied\":%d,\"flush_denied\":%d,\"write_"
           "denied\":%d,\"open_denied\":%d,\"remote_1024_unchanged\":%d}\n",
           mode, rd, flush, wr, !fresh, unchanged);
    pass = rd && flush && wr && !fresh && unchanged;
    if (fresh)
      nbd_close(fresh);
  }
  stop(&provider);
  nbd_close(a);
  nbd_close(b);
  CHECK(!unlink("disk.sock"));
  launch(plugin, dest, false);
  struct nbd_handle *restart = client();
  CHECK(waitpid(provider, NULL, WNOHANG) == 0);
  bool marked = !access("replica.pending", F_OK);
  pass = pass && !restart && marked;
  printf("{\"mode\":\"%s\",\"blocked_restart\":%d,\"marked\":%d,\"pass\":%d}\n",
         mode, !restart, marked, pass);
  if (restart)
    nbd_close(restart);
  stop(&provider);
  CHECK(!unlink("disk.sock"));
  launch(fallback_plugin, dest, false);
  struct nbd_handle *fallback = client();
  CHECK(waitpid(provider, NULL, WNOHANG) == 0);
  printf("{\"mode\":\"%s\",\"blocked_local_restart\":%d}\n", mode, !fallback);
  if (fallback) {
    nbd_close(fallback);
    pass = false;
  }
  if (lost) {
    CHECK(waitpid(service, NULL, WNOHANG) == 0);
    CHECK(pread(backing, buf, 512, 512) == 512 && !memcmp(buf, bytes, 512));
    CHECK(pread(local, buf, 512, 512) == 512 && !memcmp(buf, zero, 512));
  }
  cleanup();
  close(local);
  close(backing);
  CHECK(!chdir(".."));
  return pass;
}
int main(int argc, char **argv) {
  CHECK((argc == 4 || argc == 5) && argv[1][0] == '/' && argv[2][0] == '/' &&
        argv[3][0] == '/' && !atexit(cleanup));
  late_filter = argv[3];
  setbuf(stdout, NULL);
  CHECK(!setenv("AOS_REMOTE_LANES", ".", 1));
  CHECK(!unsetenv("AOS_TEST_LOST_ACK"));
  memset(grant, 'a', 64);
  if (argc == 5) {
    CHECK(!strcmp(argv[4], "lost-ack"));
    bool source = scenario(argv[1], argv[2], "lost-source", false);
    bool destination = scenario(argv[1], argv[2], "lost-destination", true);
    return !(source && destination);
  }
  bool pass = scenario(argv[1], argv[2], "local", false);
  pass &= scenario(argv[1], argv[2], "remote", true);
  if (pass)
    pass &= scenario(argv[1], argv[2], "cut", true);
  if (pass)
    pass &= scenario(argv[1], argv[2], "handshake", false);
  if (pass)
    pass &= scenario(argv[1], argv[2], "write", true);
  if (pass)
    pass &= scenario(argv[1], argv[2], "late", false);
  return !pass;
}
