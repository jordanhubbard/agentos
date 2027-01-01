// Linux lab only. One private 64 MiB or installed EFI image, one local
// authority lock. Each connection retains its original grant across owner
// changes.
#define _GNU_SOURCE
#define NBDKIT_API_VERSION 2
#define THREAD_MODEL NBDKIT_THREAD_MODEL_SERIALIZE_REQUESTS
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <nbdkit-plugin.h>
#include <openssl/crypto.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>

#define CAPACITY (64u << 20)
static uint64_t capacity = CAPACITY;
#define KEY 64
static int root = -1;
static bool fault, guest, source, destination;
// Pin the actual objects for the provider's lifetime, including gaps
// between clients. Each client still needs its own open file description
// for flock. The owner and writer files rotate and must not be pinned.
static int gate_pin = -1, disk_pin = -1;
static const char *disk_name;
static struct stat gate_id, disk_id;
#define INTENT "replica.pending"
#ifdef AOS_LIVE_REPLICA
#include <libnbd.h>
#include <pthread.h>
#include <time.h>
// All clients of this provider share one authenticated worker lane.
// Serialize the complete exchange across nbdkit connections. Never
// acknowledge locally after a broken connection or a remote refusal.
static struct nbd_handle *replica;
static pthread_mutex_t lane_lock = PTHREAD_MUTEX_INITIALIZER;
static bool failed;

// The epoch controller allows three seconds for gate acquisition. Bound
// remote progress under the same gate, including the first negotiation.
// A timeout does not imply that the peer discarded the submitted write.
enum { LANE_MS = 3000 };
static int64_t now_ms(void) {
  struct timespec ts;
  if (clock_gettime(CLOCK_MONOTONIC, &ts))
    return -1;
  return ts.tv_sec * INT64_C(1000) + ts.tv_nsec / 1000000;
}

static bool await_lane(int64_t end, int64_t cookie) {
  for (;;) {
    int64_t now = now_ms();
    if (now < 0 || now >= end) {
      nbdkit_error("replica %s deadline", cookie ? "write" : "handshake");
      return false;
    }
    int done = cookie ? nbd_aio_command_completed(replica, cookie)
                      : nbd_aio_is_ready(replica);
    if (done)
      return done == 1;
    if (nbd_aio_is_dead(replica) || nbd_aio_is_closed(replica) ||
        nbd_poll(replica, (int)(end - now)) < 0)
      return false;
  }
}

static bool mirror(const void *data, uint32_t count, uint64_t offset) {
  const char *dir = getenv("AOS_REMOTE_LANES");
  char path[108];
  if (!dir || (!source && !destination) || !count || (count | offset) % 512)
    return false;
  int n = snprintf(path, sizeof path, "%s/%s/guest-block", dir,
                   source ? "alpha" : "beta");
  if (n <= 0 || n >= (int)sizeof path || pthread_mutex_lock(&lane_lock))
    return false;
  int64_t start = now_ms();
  if (start < 0)
    failed = true;
  int64_t end = start + LANE_MS;
  if (!replica && !failed) {
    replica = nbd_create();
    if (!replica || nbd_aio_connect_unix(replica, path) || !await_lane(end, 0) ||
        nbd_get_size(replica) != CAPACITY)
      failed = true;
  }
  if (!failed) {
    int64_t cookie = nbd_aio_pwrite(replica, data, count, offset,
                                    NBD_NULL_COMPLETION, 0);
    failed = cookie <= 0 || !await_lane(end, cookie);
  }
  // Retire any outstanding command before returning its borrowed buffer.
  if (failed && replica) {
    nbd_close(replica);
    replica = NULL;
  }
  bool ok = !failed;
  if (!ok)
    nbdkit_error("remote write unconfirmed at %" PRIu64, offset);
  pthread_mutex_unlock(&lane_lock);
  return ok;
}
#endif
struct client {
  int gate, disk;
  char grant[KEY];
};

static int config(const char *key, const char *value) {
  if (!strcmp(key, "efi-bytes") && capacity == CAPACITY) {
    if (!strcmp(value, "8724152320"))
      capacity = UINT64_C(8724152320);
    else if (!strcmp(value, "8725200896"))
      capacity = UINT64_C(8725200896);
    else
      return -1;
    return 0;
  }
  if (!strcmp(key, "destination") && !strcmp(value, "yes")) {
    destination = true;
    return 0;
  }
  if (!strcmp(key, "source") && !strcmp(value, "yes")) {
    source = true;
    return 0;
  }
  if (!strcmp(key, "guest") && !strcmp(value, "yes")) {
    guest = true;
    return 0;
  }
  if (!strcmp(key, "fault") && !strcmp(value, "readonly")) {
    fault = true;
    return 0;
  }
  if (strcmp(key, "root") || root != -1)
    return -1;
  root = open(value, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
  struct stat st;
  if (root < 0 || fstat(root, &st) || st.st_uid != geteuid() ||
      (st.st_mode & 077))
    return -1;
  return 0;
}

static int local(const char *name, int flags, off_t size) {
  int fd = openat(root, name, flags | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
  struct stat st;
  if (fd < 0)
    return -1;
  if (fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_nlink != 1 ||
      st.st_size != size || st.st_uid != geteuid()) {
    close(fd);
    return -1;
  }
  return fd;
}

static int pin_resources(void) {
  if (root < 0 ||
      (capacity != CAPACITY && (source || destination || guest || fault)))
    return -1;
  disk_name = source ? "source.raw" : "work.raw";
  gate_pin = local("gate", O_PATH, 0);
  disk_pin = local(disk_name, O_PATH, capacity);
  if (gate_pin < 0 || disk_pin < 0 || fstat(gate_pin, &gate_id) ||
      fstat(disk_pin, &disk_id)) {
    nbdkit_error("cannot pin epoch gate and backing disk");
    return -1;
  }
  return 0;
}

static void unpin_resources(void) {
  if (gate_pin >= 0)
    close(gate_pin);
  if (disk_pin >= 0)
    close(disk_pin);
  if (root >= 0)
    close(root);
}

static bool matches(const struct stat *actual, const struct stat *expected) {
  return actual->st_dev == expected->st_dev &&
         actual->st_ino == expected->st_ino && S_ISREG(actual->st_mode) &&
         actual->st_nlink == 1 && actual->st_uid == expected->st_uid &&
         actual->st_size == expected->st_size;
}

static bool resources_current(void) {
  struct stat st;
  return !fstatat(root, "gate", &st, AT_SYMLINK_NOFOLLOW) &&
         matches(&st, &gate_id) &&
         !fstatat(root, disk_name, &st, AT_SYMLINK_NOFOLLOW) &&
         matches(&st, &disk_id);
}

static void disconnect_client(void *handle) {
  struct client *c = handle;
  if (c->gate >= 0)
    close(c->gate);
  if (c->disk >= 0)
    close(c->disk);
  OPENSSL_cleanse(c, sizeof *c);
  free(c);
}

// The lock covers the owner read, disk operation and durable completion.
// Ownership changes use the same stable inode, never the renamed file.
static int enter(struct client *c) {
  if (flock(c->gate, LOCK_EX))
    return -1;
  // A failed or killed replica writer can leave the two histories
  // divergent. Refuse all clients, including a local-only restart.
  struct stat st;
  if (!fstatat(root, INTENT, &st, AT_SYMLINK_NOFOLLOW) || errno != ENOENT) {
    nbdkit_error("unresolved replica write");
    flock(c->gate, LOCK_UN);
    nbdkit_set_error(EIO);
    return -1;
  }
  int fd = local("owner", O_RDONLY, KEY);
  char key[KEY];
  bool ok = resources_current() && fd >= 0 && read(fd, key, KEY) == KEY &&
            CRYPTO_memcmp(c->grant, key, KEY) == 0;
  if (fd >= 0)
    close(fd);
  OPENSSL_cleanse(key, sizeof key);
  if (ok)
    return 0;
  flock(c->gate, LOCK_UN);
  nbdkit_set_error(EPERM);
  return -1;
}
static int leave(struct client *c, bool ok) {
  if (ok && !resources_current())
    ok = false;
  if (flock(c->gate, LOCK_UN) || !ok) {
    nbdkit_set_error(EIO);
    return -1;
  }
  return 0;
}
static void *connect_client(int readonly) {
  const char *grant = nbdkit_export_name();
  if (readonly || nbdkit_peer_uid() != geteuid() || !grant ||
      strlen(grant) != KEY)
    return NULL;
  struct client *c = calloc(1, sizeof *c);
  if (!c)
    return NULL;
  memcpy(c->grant, grant, KEY);
  c->gate = local("gate", O_RDWR, 0);
  c->disk = local(disk_name, fault ? O_RDONLY : O_RDWR, capacity);
  struct stat st;
  if (c->gate < 0 || c->disk < 0 || fstat(c->gate, &st) ||
      !matches(&st, &gate_id) || fstat(c->disk, &st) ||
      !matches(&st, &disk_id) || enter(c) || leave(c, true)) {
    disconnect_client(c);
    return NULL;
  }
  return c;
}
static int64_t size(void *handle) {
  (void)handle;
  return capacity;
}
static int read_block(void *handle, void *data, uint32_t count, uint64_t offset,
                      uint32_t flags) {
  struct client *c = handle;
  if (enter(c))
    return -1;
  if (guest && !faccessat(root, "fail-read", F_OK, 0)) {
    nbdkit_error("injected storage read error");
    return leave(c, false);
  }
  return leave(c, !flags && offset <= capacity && count <= capacity - offset &&
                      pread(c->disk, data, count, offset) == count);
}
static int write_block(void *handle, const void *data, uint32_t count,
                       uint64_t offset, uint32_t flags) {
  struct client *c = handle;
  // Deterministic pre-lock cut for one old request in this lab only.
  bool held = guest && offset == (6u << 20) + 8192 && count == 4096;
  bool pending = source && offset >= (8u << 20) &&
                 offset < (8u << 20) + 32768 &&
                 !faccessat(root, "arm-hold", F_OK, 0) &&
                 unlinkat(root, "arm-hold", 0) == 0;
  if (pending || held ||
      (capacity == CAPACITY && !guest && !source && !destination &&
       offset == (6u << 20) + 1024 && count == 512 &&
       ((const uint8_t *)data)[0] == 0xff)) {
    int fd =
        openat(root, "queued", O_CREAT | O_EXCL | O_WRONLY | O_CLOEXEC, 0600);
    if (fd < 0)
      return -1;
    close(fd);
    for (int i = 0; faccessat(root, "release", F_OK, 0); i++) {
      if (i >= (guest || pending ? 4500 : 1000)) {
        nbdkit_set_error(EIO);
        return -1;
      }
      usleep(10000);
    }
  }
  if (enter(c)) {
    if (held || source || destination || capacity != CAPACITY)
      fprintf(stderr,
              "fenced peer=%" PRId64 " offset=%" PRIu64 " count=%" PRIu32 "\n",
              nbdkit_peer_pid(), offset, count);
    return -1;
  }
  // The controller publishes one local QEMU PID after quorum admission.
  // enter() already pinned this connection's grant under the rotation lock.
  if (destination) {
    int64_t pid = -1;
    int fd = local("writer", O_RDONLY, sizeof pid);
    bool admitted = fd >= 0 && read(fd, &pid, sizeof pid) == sizeof pid &&
                    pid > 0 && pid == nbdkit_peer_pid();
    if (fd >= 0)
      close(fd);
    if (!admitted) {
      fprintf(stderr,
              "withheld peer=%" PRId64 " offset=%" PRIu64 " count=%" PRIu32
              "\n",
              nbdkit_peer_pid(), offset, count);
      if (leave(c, true) == 0)
        nbdkit_set_error(EPERM);
      return -1;
    }
  }
  if ((flags & ~NBDKIT_FLAG_FUA) || offset > capacity || count > capacity - offset)
    return leave(c, false);
#ifdef AOS_LIVE_REPLICA
  if (!count || (count | offset) % 512)
    return leave(c, false);
  // The shared gate serializes the marker with requests and grant
  // changes. This lab covers process death on a running host only.
  int intent = openat(root, INTENT, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC, 0600);
  if (intent < 0 || close(intent) || !mirror(data, count, offset))
    return leave(c, false);
#endif
  bool ok = pwrite(c->disk, data, count, offset) == count &&
            fdatasync(c->disk) == 0;
#ifdef AOS_LIVE_REPLICA
  if (ok && (!resources_current() || unlinkat(root, INTENT, 0))) {
    nbdkit_error("cannot complete replica write");
    return leave(c, false);
  }
#endif
  if (!ok)
    nbdkit_error("backing write failed: %m");
  else
    fprintf(stderr,
            "synced peer=%" PRId64 " offset=%" PRIu64 " count=%" PRIu32 "\n",
            nbdkit_peer_pid(), offset, count);
  if (pending && ok)
    fprintf(stderr,
            "held-sync peer=%" PRId64 " offset=%" PRIu64 " count=%" PRIu32 "\n",
            nbdkit_peer_pid(), offset, count);
  return leave(c, ok);
}
static int flush_block(void *handle, uint32_t flags) {
  struct client *c = handle;
  if (enter(c))
    return -1;
  return leave(c, !flags && fdatasync(c->disk) == 0);
}
static struct nbdkit_plugin plugin = {
    .name = "aos-epoch",
    .config = config,
    .config_complete = pin_resources,
    .unload = unpin_resources,
    .open = connect_client,
    .close = disconnect_client,
    .get_size = size,
    .pread = read_block,
    .pwrite = write_block,
    .flush = flush_block,
};
NBDKIT_REGISTER_PLUGIN(plugin)
