// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/file.h>
#ifdef CM5_POOL_TEST
#include <sys/resource.h>
#endif

// Dedicated, operator-provisioned per-worker directory. Both complete
// signed snapshots are mandatory. Never treat absence as fresh enrollment.
static int policy_dir = -1;
static const char *const operator_list = "local.der";
static const char *const delivered_list = "received.der";
static const char *const pending_list = "policy.pending";

static bool policy_lock(const char *path) {
  struct stat st;
  policy_dir = open(path, O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW);
  return policy_dir >= 0 && !fstat(policy_dir, &st) &&
         st.st_uid == geteuid() && !(st.st_mode & 077) &&
         !flock(policy_dir, LOCK_EX | LOCK_NB) &&
         fstatat(policy_dir, pending_list, &st, AT_SYMLINK_NOFOLLOW) == -1 &&
         errno == ENOENT;
}

static size_t policy_read(const char *name, unsigned char *data) {
  int fd = openat(policy_dir, name,
                  O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
  if (fd < 0)
    return 0;
  struct stat st, source;
  bool ok = !fstat(fd, &st) && S_ISREG(st.st_mode) &&
            st.st_uid == geteuid() && !(st.st_mode & 077) &&
            st.st_nlink == 1 && st.st_size > 0 && st.st_size <= CRL_LIMIT &&
            !stat(crl_path, &source) &&
            (st.st_dev != source.st_dev || st.st_ino != source.st_ino) &&
            read(fd, data, CRL_LIMIT) == st.st_size;
  close(fd);
  return ok ? (size_t)st.st_size : 0;
}

// After a failed write leave the pending record for operator recovery.
// No further execution, acknowledgement or connection on a failed commit.
static void policy_save(const char *name, const unsigned char *data, size_t n) {
#ifdef CM5_POOL_TEST
  if (getenv("CM5_SHORT_POLICY")) {
    struct rlimit size = {96, 96};
    if (signal(SIGXFSZ, SIG_IGN) == SIG_ERR || setrlimit(RLIMIT_FSIZE, &size))
      exit(3);
  }
#endif
  int fd = openat(policy_dir, pending_list,
                  O_CREAT | O_EXCL | O_WRONLY | O_NOFOLLOW | O_CLOEXEC, 0600);
  if (fd < 0 || write(fd, data, n) != (ssize_t)n || fsync(fd) || close(fd) ||
      fsync(policy_dir)) {
    fprintf(stderr, "worker policy staging failed\n");
    exit(2);
  }
#ifdef CM5_POOL_TEST
  if (getenv("CM5_STOP_STAGED"))
    raise(SIGKILL);
#endif
  if (renameat(policy_dir, pending_list, policy_dir, name) || fsync(policy_dir)) {
    fprintf(stderr, "worker policy publication failed\n");
    exit(2);
  }
#ifdef CM5_POOL_TEST
  if (getenv("CM5_STOP_PUBLISHED"))
    raise(SIGKILL);
#endif
}
