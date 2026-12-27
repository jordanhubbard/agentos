// SPDX-License-Identifier: BSD-2-Clause
// Lab only. Keep one accepted file write in flight across disconnect.
// nbdkit's ordinary delay filter cancels its sleep when the client leaves.
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <nbdkit-filter.h>
#include <time.h>

static int delayed_write(nbdkit_next *next, void *handle, const void *buf,
                         uint32_t count, uint64_t offset, uint32_t flags,
                         int *err) {
  (void)handle;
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
