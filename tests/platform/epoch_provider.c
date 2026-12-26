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
#ifdef AOS_LIVE_REPLICA
#include <libnbd.h>
#include <pthread.h>
// All clients of this provider share one authenticated worker lane.
// Serialize the complete exchange across nbdkit connections. Never
// acknowledge locally after a broken connection or a remote refusal.
static struct nbd_handle *replica;
static pthread_mutex_t lane_lock = PTHREAD_MUTEX_INITIALIZER;
static bool failed;
static bool mirror(const void *data, uint32_t count, uint64_t offset) {
  const char *dir = getenv("AOS_REMOTE_LANES");
  char path[108];
  if (!dir || (!source && !destination) || !count || (count | offset) % 512)
    return false;
  int n = snprintf(path, sizeof path, "%s/%s/guest-block", dir,
                   source ? "alpha" : "beta");
  if (n <= 0 || n >= (int)sizeof path || pthread_mutex_lock(&lane_lock))
    return false;
  if (!replica && !failed) {
    replica = nbd_create();
    if (!replica || nbd_connect_unix(replica, path) ||
        nbd_get_size(replica) != CAPACITY)
      failed = true;
  }
  if (!failed && nbd_pwrite(replica, data, count, offset, 0))
    failed = true;
  bool ok = !failed;
  if (!ok)
    nbdkit_error("remote write refused at %" PRIu64, offset);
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
  bool ok = !(flags & ~NBDKIT_FLAG_FUA) && offset <= capacity &&
            count <= capacity - offset &&
#ifdef AOS_LIVE_REPLICA
            mirror(data, count, offset) &&
#endif
            pwrite(c->disk, data, count, offset) == count &&
            fdatasync(c->disk) == 0;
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
