// SPDX-License-Identifier: BSD-2-Clause
// Lab only. Keep one accepted file write in flight across disconnect.
// nbdkit's ordinary delay filter cancels its sleep when the client leaves.
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <nbdkit-filter.h>
#include <signal.h>
#include <stdlib.h>
#include <time.h>

static int delayed_write(nbdkit_next *next, void *handle, const void *buf,
                         uint32_t count, uint64_t offset, uint32_t flags,
                         int *err) {
  (void)handle;
  // The controller observes the stopped file server and reads the
  // backing file independently before killing the waiting provider.
  if (getenv("AOS_TEST_LOST_ACK")) {
    int rc = next->pwrite(next, buf, count, offset, flags, err);
    if (!rc && offset == 512 && raise(SIGSTOP)) {
      *err = EIO;
      return -1;
    }
    return rc;
  }
  struct timespec delay = {.tv_sec = 2};
  while (nanosleep(&delay, &delay)) {
    if (errno != EINTR) {
      *err = errno;
      return -1;
    }
  }
  return next->pwrite(next, buf, count, offset, flags, err);
}

static struct nbdkit_filter late = {
    .name = "epoch-late",
    .pwrite = delayed_write,
};
NBDKIT_REGISTER_FILTER(late)
