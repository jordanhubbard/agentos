// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "checkpoint.h"
#include "pool.h"
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <openssl/evp.h>
#include <openssl/rand.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

#define REQUIRE(x)                                                             \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "checkpoint rejected %s\n", #x);                         \
      exit(2);                                                                 \
    }                                                                          \
  } while (0)

#include "permit.h"

static int dir = -1;
static unsigned char map_key[32];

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

static int publish(int directory, const char *name, const unsigned char sum[32],
                   const void *data, size_t bytes) {
  int fd = openat(directory, ".", O_WRONLY | O_TMPFILE | O_CLOEXEC, 0600);
  if (fd < 0)
    return errno;
  FILE *fp = fdopen(fd, "wb");
  if (!fp) {
    int error = errno;
    close(fd);
    return error;
  }
  // Publish a complete, synced anonymous inode without replacing a record.
  char path[64];
  snprintf(path, sizeof(path), "/proc/self/fd/%d", fd);
  int error = 0;
  errno = 0;
  if (fwrite(sum, 1, 32, fp) != 32 || fwrite(data, 1, bytes, fp) != bytes ||
      fflush(fp) || ferror(fp) || fsync(fd) ||
      linkat(AT_FDCWD, path, directory, name, AT_SYMLINK_FOLLOW) ||
      fsync(directory))
    error = errno ? errno : EIO;
  if (fclose(fp) && !error)
    error = errno ? errno : EIO;
  return error;
}

static const char *roster_name;
static int policy_dir = -1;
static const char revision_name[] = "crl.v2";
static const char staging[] = "crl.pending";
static const struct crl_revision *current;
static const struct member_roster *enrolled;

static bool private_record(int fd, size_t bytes) {
  struct stat st;
  return fd >= 0 && !fstat(fd, &st) && S_ISREG(st.st_mode) &&
         st.st_uid == geteuid() && !(st.st_mode & 077) && st.st_nlink == 1 &&
         st.st_size == (off_t)bytes;
}

static bool absent(int directory, const char *name) {
  struct stat st;
  return fstatat(directory, name, &st, AT_SYMLINK_NOFOLLOW) == -1 && errno == ENOENT;
}

const char *worker_start(int state, const char *path, const unsigned char leaf[32],
                         const struct crl_revision *local,
                         const struct crl_revision *received) {
  const char *marker = "worker.quorum.v1";
  const char *bound = "worker.quorum.v2";
  const char *scoped = "worker.quorum.v3";
  const char *confirmed = "worker.quorum.v4";
#if defined(CM5_GATEWAY) || defined(CM5_FLEET_SCOPE)
  REQUIRE(absent(state, marker) && absent(state, bound));
  bool confirm = getenv("CM5_FINISH_ACK") != NULL;
  REQUIRE(absent(state, confirm ? scoped : confirmed));
  bound = confirm ? confirmed : scoped;
  const size_t extra = 65;
#else
  REQUIRE(absent(state, scoped) && absent(state, confirmed));
  // Unscoped worker permits do not name a v4 job.
  REQUIRE(!path || !getenv("CM5_FINISH_ACK"));
  const size_t extra = 0;
#endif
  if (!path) {
    REQUIRE(absent(state, marker));
    REQUIRE(absent(state, bound));
    return NULL;
  }
  bool pinned = !absent(state, bound);
#if defined(CM5_GATEWAY) || defined(CM5_FLEET_SCOPE)
  REQUIRE(pinned);
#endif
  if (pinned)
    REQUIRE(absent(state, marker));
  char id[65], row[65], scope[sizeof("worker/") + 64];
  for (unsigned i = 0; i < 32; ++i)
    snprintf(id + 2 * i, 3, "%02x", (unsigned)leaf[i]);
  int fd = openat(state, pinned ? bound : marker,
                  O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
  static char coordinator[65];
  REQUIRE(private_record(fd, sizeof(row) + (pinned ? sizeof(coordinator) : 0) + extra) &&
          read(fd, row, sizeof(row)) == sizeof(row) &&
          (!pinned || read(fd, coordinator, sizeof(coordinator)) == sizeof(coordinator)));
#if defined(CM5_GATEWAY) || defined(CM5_FLEET_SCOPE)
  static char job[65];
  REQUIRE(read(fd, job, sizeof(job)) == sizeof(job) && job[64] == '\n');
  job[64] = 0;
  REQUIRE(strspn(job, "0123456789abcdef") == 64);
  permit.worker_job = job;
#endif
  REQUIRE(!close(fd));
  REQUIRE(!memcmp(row, id, 64) && row[64] == '\n');
  if (pinned) {
    REQUIRE(coordinator[64] == '\n');
    coordinator[64] = 0;
    REQUIRE(strspn(coordinator, "0123456789abcdef") == 64);
    permit.coordinator = coordinator;
  }
  read_permit(path, NULL, local, received);
  REQUIRE(!strcmp(permit.job, id));
  snprintf(scope, sizeof(scope), "worker/%s", id);
  consume_start(scope, "worker");
  return permit.coordinator;
}

#if defined(CM5_GATEWAY) || defined(CM5_FLEET_SCOPE)
bool launch_scope(unsigned char scope[LAUNCH_SCOPE_BYTES]) {
  if (!permit.consumed)
    return false;
  // Worker permit.job identifies its leaf. Only the separate, pinned
  // third enrollment line names the job it is allowed to serve.
  memcpy(scope, permit.worker_job ? permit.worker_job : permit.job, 64);
  memcpy(scope + 64, permit.epoch, 32);
  return true;
}
#endif

static void revision_checksum(unsigned char sum[32],
                              const struct crl_revision *revision) {
  digest(sum, revision_name, sizeof(revision_name), enrolled->job_id,
         sizeof(enrolled->job_id), revision, sizeof(*revision));
}

// The directory lock serializes updates. If interrupted after linking the
// pending record, fail closed on restart until the operator restores policy.
bool checkpoint_advance(const struct crl_revision *revision) {
  if (!enrolled)
    return true;
  unsigned char sum[32];
  revision_checksum(sum, revision);
  int error = publish(policy_dir, staging, sum, revision, sizeof(*revision));
  if (!error && (renameat(policy_dir, staging, policy_dir, revision_name) ||
                 fsync(policy_dir)))
    error = errno ? errno : EIO;
  if (error)
    fprintf(stderr, "checkpoint rejected policy write errno %d\n", error);
  return !error;
}

static void check_revision(void) {
  REQUIRE(absent(policy_dir, staging));
  int fd = openat(policy_dir, revision_name,
                  O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
  unsigned char stored[32], sum[32];
  struct crl_revision saved;
  REQUIRE(private_record(fd, sizeof(saved) + sizeof(stored)) &&
          read(fd, stored, sizeof(stored)) == sizeof(stored) &&
          read(fd, &saved, sizeof(saved)) == sizeof(saved) && !close(fd));
  revision_checksum(sum, &saved);
  REQUIRE(!memcmp(sum, stored, sizeof(sum)) && saved.number > 0);
  REQUIRE(current->number >= saved.number);
  if (current->number == saved.number)
    REQUIRE(!memcmp(current->hash, saved.hash, sizeof(saved.hash)));
  else if (!checkpoint_advance(current))
    exit(2);
}

static void roster_checksum(unsigned char sum[32],
                            const struct member_roster *r) {
  digest(sum, roster_name, strlen(roster_name) + 1, r, sizeof(*r), NULL, 0);
}

void checkpoint_id(char text[JOB_TEXT_SIZE], const struct member_roster *roster) {
  for (size_t i = 0; i < sizeof(roster->job_id); ++i)
    snprintf(text + 2 * i, 3, "%02x", (unsigned)roster->job_id[i]);
}

// Copies of a directory do not share flock. Hold an unlistened abstract
// socket until process exit, including while suspended or updating policy.
// Bind is atomic among participating coordinators in one Linux netns.
static bool claim_job(const struct member_roster *roster) {
  static const char prefix[] = "\0agentos.cm5.job.";
  struct sockaddr_un addr = {.sun_family = AF_UNIX};
  enum { offset = sizeof(prefix) - 1, bytes = offset + sizeof(roster->job_id) };
  _Static_assert(bytes <= sizeof(addr.sun_path), "job claim name too long");
  memcpy(addr.sun_path, prefix, offset);
  memcpy(addr.sun_path + offset, roster->job_id, sizeof(roster->job_id));
  int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  if (fd < 0 || bind(fd, (struct sockaddr *)&addr,
           offsetof(struct sockaddr_un, sun_path) + bytes)) {
    fprintf(stderr, "checkpoint rejected job %s\n",
            errno == EADDRINUSE ? "already active" : "claim failed");
    if (fd >= 0)
      close(fd);
    return false;
  }
  // Retain the abstract name until the coordinator exits.
  return true;
}

static int lock_directory(const char *path) {
  int fd = open(path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
  struct stat st;
  REQUIRE(fd >= 0 && !fstat(fd, &st) && st.st_uid == geteuid() &&
          !(st.st_mode & 077));
  REQUIRE(!flock(fd, LOCK_EX | LOCK_NB));
  return fd;
}

static void require_empty(int directory) {
  DIR *entries = fdopendir(openat(directory, ".", O_DIRECTORY | O_CLOEXEC));
  REQUIRE(entries);
  errno = 0;
  struct dirent *e;
  while ((e = readdir(entries)))
    REQUIRE(!strcmp(e->d_name, ".") || !strcmp(e->d_name, ".."));
  REQUIRE(!errno && !closedir(entries));
}

bool checkpoint_open(const char *path, struct member_roster *roster,
                     const struct crl_revision *revision) {
  const char *expected = getenv("CM5_CHECKPOINT_JOB");
  const char *scope = getenv("CM5_CHECKPOINT_SCOPE");
  // Fresh, explicitly selected TLS jobs only. Keep policy-bound formats
  // boot-local until their independent launch authorities support reboot.
  REQUIRE(!scope || (!strcmp(scope, "job") && path && expected && *expected &&
                     !revision && !getenv("CM5_CRL")));
  const char *state = getenv("CM5_CRL_STATE");
  const char *grant = getenv("CM5_PERMIT_DIR");
  REQUIRE(!grant || state);
  if (grant)
    read_permit(grant, revision, NULL, NULL);
  REQUIRE(!expected || path);
  REQUIRE(!state || (revision && expected && path));
  if (!path)
    return false;
  current = revision;
  dir = lock_directory(path);
  // Use a separate roster name and checksum domain. A missing external
  // directory must never turn a restored copy into a local-policy job.
  policy_dir = state ? lock_directory(state) : dir;
  // setup has already checked the wire profile. Include it in the
  // roster checksum domain before advancing policy or spending a grant.
  bool sync_policy = getenv("CM5_CRL_SYNC") != NULL;
  REQUIRE(!sync_policy || current);
  if (getenv("CM5_FINISH_ACK")) {
    REQUIRE(sync_policy);
    roster_name = grant ? "members.quorum.v4" :
                  state ? "members.external.v4" : "members.crl.v4";
  } else if (grant)
    roster_name = sync_policy ? "members.quorum.v3" : "members.quorum.v2";
  else if (state)
    roster_name = sync_policy ? "members.external.v3" : "members.external.v2";
  else if (current)
    roster_name = sync_policy ? "members.crl.v3" : "members.crl.v2";
  else
    roster_name = scope ? "members.job.v1" : "members.v2";
  const char *formats[] = {"members.job.v1", "members.v1", "members.crl.v1", "crl.v1",
                           "members.v2", "members.crl.v2", "members.external.v2",
                           "members.quorum.v2", "members.crl.v3",
                           "members.external.v3", "members.quorum.v3",
                           "members.crl.v4", "members.external.v4",
                           "members.quorum.v4"};
  for (size_t i = 0; i < sizeof(formats) / sizeof(*formats); i++)
    REQUIRE(!strcmp(formats[i], roster_name) || absent(dir, formats[i]));
  if (!current || state)
    REQUIRE(absent(dir, revision_name) && absent(dir, staging));
  int fd =
      openat(dir, roster_name, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
  if (fd < 0 && errno == ENOENT) {
    REQUIRE(!expected || !strcmp(expected, "new"));
    // A missing roster in an existing job must never reopen enrollment.
    require_empty(dir);
    if (state)
      require_empty(policy_dir);
    return false;
  }
  struct member_roster saved;
  unsigned char stored[32], actual[32];
  REQUIRE(private_record(fd, sizeof(saved) + sizeof(stored)));
  FILE *fp = fdopen(fd, "rb");
  REQUIRE(fp && fread(stored, 1, sizeof(stored), fp) == sizeof(stored) &&
          fread(&saved, 1, sizeof(saved), fp) == sizeof(saved) && !fclose(fp));
  roster_checksum(actual, &saved);
  REQUIRE(!memcmp(actual, stored, sizeof(actual)));
  REQUIRE(!memcmp(saved.coordinator, roster->coordinator,
                  sizeof(saved.coordinator)));
  if (expected) {
    char id[JOB_TEXT_SIZE];
    checkpoint_id(id, &saved);
    REQUIRE(!strcmp(expected, id));
    REQUIRE(!grant || !strcmp(permit.job, id));
  }
  if (!claim_job(&saved))
    exit(2);
  *roster = saved;
  if (current) {
    enrolled = roster;
    check_revision();
  }
  return true;
}

bool checkpoint_enroll(struct member_roster *roster) {
  if (dir < 0)
    return true;
  unsigned char sum[32];
  if (permit.directory >= 0) {
    for (size_t i = 0; i < sizeof(roster->job_id); ++i)
      REQUIRE(sscanf(permit.job + 2 * i, "%2hhx", &roster->job_id[i]) == 1);
  } else {
    REQUIRE(RAND_bytes(roster->job_id, sizeof(roster->job_id)) == 1);
  }
  if (!claim_job(roster))
    return false;
  roster_checksum(sum, roster);
  if (current) {
    enrolled = roster;
    if (!checkpoint_advance(current))
      return false;
  }
  int error = publish(dir, roster_name, sum, roster, sizeof(*roster));
  if (error)
    fprintf(stderr, "checkpoint rejected roster write errno %d\n", error);
  return !error;
}

// Attempt numbers and worker identities may change on re-execution.
static void checksum(unsigned char *sum, const uint32_t *h,
                     const uint32_t *words) {
  const uint32_t fields[] = {h[MAP], h[OFFSET], h[LENGTH]};
  digest(sum, map_key, sizeof(map_key), fields, sizeof(fields), words,
         4 * h[LENGTH]);
}

int checkpoint_save(const uint32_t *h, const uint32_t *output) {
  if (dir < 0)
    return 0;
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
  return publish(dir, name, sum, words, 4 * h[LENGTH]);
}

bool checkpoint_restore(struct work_queue *q, uint32_t stage, uint32_t count,
                        const uint32_t *input, uint32_t *staged,
                        const void *profile, size_t profile_bytes,
                        void (*authorize)(void)) {
  if (dir < 0)
    return true;
  const uint32_t fields[] = {2, stage, count, input != NULL};
  digest(map_key, profile, profile_bytes, fields, sizeof(fields), input,
         input ? count * 4 : 0);
  bool restored = false;
  bool present[POOL_TILES] = {false};
  uint32_t map = q->tasks[0][MAP];
  q->next = q->tiles;
  for (unsigned i = q->tiles; i-- > 0;) {
    const uint32_t *h = q->tasks[i];
    char name[48];
    filename(name, h);
    int fd = openat(dir, name, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
    if (fd < 0 && errno == ENOENT)
      continue;
    unsigned char stored[32], actual[32];
    if (!private_record(fd, sizeof(stored) + 4 * h[LENGTH])) {
      if (fd >= 0)
        close(fd);
      fprintf(stderr, "checkpoint rejected private_record %s\n", name);
      return false;
    }
    uint32_t *words = staged + h[OFFSET];
    FILE *fp = fdopen(fd, "rb");
    if (!fp) {
      close(fd);
      fprintf(stderr, "checkpoint rejected fdopen %s\n", name);
      return false;
    }
    bool complete = fread(stored, 1, sizeof(stored), fp) == sizeof(stored) &&
                    fread(words, 4, h[LENGTH], fp) == h[LENGTH] && !ferror(fp);
    if (fclose(fp) || !complete) {
      fprintf(stderr, "checkpoint rejected read %s\n", name);
      return false;
    }
    checksum(actual, h, words);
    if (memcmp(actual, stored, sizeof(actual))) {
      fprintf(stderr, "checkpoint rejected digest %s\n", name);
      return false;
    }
    if (!pool_verify(stage, input, h[OFFSET], words, h[LENGTH])) {
      fprintf(stderr, "checkpoint rejected computation %s\n", name);
      return false;
    }
#ifdef CM5_FIELD_RECOVERY
    printf("CM5_RESTORED %u %u\n", map, h[OFFSET]);
#endif
    present[i] = true;
    restored = true;
  }
  if (restored)
    authorize();
  // Compact pending tasks backwards so retries can still append at tail.
  for (unsigned i = q->tiles; i-- > 0;) {
    const uint32_t *h = q->tasks[i];
    if (!present[i] && --q->next != i)
      memcpy(q->tasks[q->next], h, sizeof(q->tasks[i]));
  }
  q->done = q->next;
  printf("{\"resume\":%u,\"restored\":%u,\"pending\":%u}\n", map, q->done,
         q->tiles - q->done);
  return true;
}
