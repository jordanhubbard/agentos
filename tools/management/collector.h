// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <err.h>
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/stat.h>
#include <sys/reboot.h>
#include <sys/wait.h>
#include <unistd.h>
#include <poll.h>
#include <sys/socket.h>
#include <sys/un.h>
#include "capture.h"
// No published offset while the segment names are changing. A reader
// spanning a rotation must retry if the before and after reports differ.
static int start_segment(uint64_t start)
{
    if (start) {
        if (unlink(CAPTURE_PATH("capture.json"))) err(1, "withdraw offsets");
        if (rename(CAPTURE_PATH("target"), CAPTURE_PATH("previous"))) err(1, "rotate");
    }
    int output = open(CAPTURE_PATH("target"), O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (output < 0) err(1, "capture");
    int status = open(CAPTURE_PATH("capture.next"), O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (status < 0) err(1, "capture report");
    if (dprintf(status, CAPTURE_FORMAT "\n",
                start / SEGMENT, start, start ? start - SEGMENT : 0) < 0 ||
        close(status) || rename(CAPTURE_PATH("capture.next"), CAPTURE_PATH("capture.json")))
        err(1, "publish offsets");
    return output;
}

#ifndef AOS_FENCE_LAB
// The collector itself answers once per connection. An open listener alone
// is insufficient evidence of progress if the collector has been stopped.
static int capture_listener(void)
{
    int fd = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    struct sockaddr_un addr = { .sun_family = AF_UNIX, .sun_path = CAPTURE_SOCKET };
    if (fd < 0 || bind(fd, (struct sockaddr *)&addr, sizeof addr) ||
        chmod(CAPTURE_SOCKET, 0600) || listen(fd, 8))
        err(1, "capture listener");
    return fd;
}

#ifdef AOS_PC_ADMIT
#include <pc99_admit.h>
static int request_fd = -1;
static void forward_once(int port)
{
    unsigned char frame[PC99_ADMIT_BYTES];
    if (read(request_fd, frame, sizeof frame) != sizeof frame ||
        memcmp(frame, PC99_ADMIT_PREFIX, 4) ||
        write(port, frame, sizeof frame) != sizeof frame)
        errx(1, "PC admission write uncertain");
    close(request_fd);
    request_fd = -1;
}
#endif

static void wait_for_input(int input, int listener)
{
    struct pollfd fds[] = {{input, POLLIN, 0}, {listener, POLLIN, 0},
#ifdef AOS_PC_ADMIT
        {request_fd, POLLIN, 0},
#endif
    };
    for (;;) {
        if (poll(fds, sizeof fds / sizeof fds[0], -1) < 0) {
            if (errno == EINTR) continue;
            err(1, "capture poll");
        }
#ifdef AOS_USB_CONSOLE
        if (fds[0].revents & (POLLERR | POLLHUP | POLLNVAL))
            errx(1, "console disconnected");
#endif
        if (fds[1].revents & (POLLERR | POLLHUP | POLLNVAL))
            errx(1, "capture listener failed");
        // At most one reader per turn. Never block the diagnostic stream
        // on a snapshot client, even one that disconnects before the reply.
        if (fds[1].revents & POLLIN) {
            int peer = accept4(listener, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
            if (peer >= 0) {
                (void)send(peer, "!", 1, MSG_NOSIGNAL);
                close(peer);
            } else if (errno != EINTR && errno != EAGAIN && errno != ECONNABORTED)
                err(1, "capture accept");
        }
#ifdef AOS_PC_ADMIT
        if (fds[2].revents) {
            forward_once(input);
            fds[2].fd = -1;
        }
#endif
        if (fds[0].revents) return;
    }
}
#endif

static void append_capture(int *file, uint64_t *position, size_t *length,
                           const char *data, ssize_t n)
{
    int output = *file;
    uint64_t start = *position;
    size_t used = *length;
    for (size_t offset = 0; offset < (size_t)n;) {
        if (used == SEGMENT) {
            if (start > UINT64_MAX - SEGMENT) errx(1, "capture overflow");
            if (close(output)) err(1, "close capture");
            start += SEGMENT;
            output = start_segment(start);
            used = 0;
        }
        size_t len = (size_t)n - offset;
        if (len > SEGMENT - used) len = SEGMENT - used;
        ssize_t written = write(output, data + offset, len);
        if (written < 0 && errno == EINTR) continue;
        if (written < 0) err(1, "capture write");
        if (!written) errx(1, "capture stalled");
        offset += written;
        used += written;
    }
    *file = output;
    *position = start;
    *length = used;
}
