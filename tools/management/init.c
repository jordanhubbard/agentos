// SPDX-License-Identifier: BSD-2-Clause
// PID 1 of a disposable Linux service processor. Never linked into agentOS.
#define _GNU_SOURCE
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

static void mount_fs(const char *type, const char *path)
{
    if (mount(type, path, type, MS_NOSUID | MS_NOEXEC, NULL))
        err(1, "mount %s", path);
}

static pid_t spawn(char *const argv[])
{
    pid_t child = fork();
    if (child < 0) err(1, "fork");
    if (!child) {
        execv(argv[0], argv);
        err(1, "%s", argv[0]);
    }
    return child;
}

static void run(char *const argv[])
{
    int status;
    if (waitpid(spawn(argv), &status, 0) < 0 || status != 0)
        errx(1, "setup failed: %s", argv[0]);
}

// Device indices depend on PCI enumeration. Require the named port.
static void port(char path[80], int nr, const char *role)
{
    for (int tries = 0; tries < 50; tries++) {
        for (int i = 0; i < 8; ++i) {
            char name[32];
            snprintf(path, 80, "/sys/class/virtio-ports/vport%dp%d/name", i, nr);
            FILE *fp = fopen(path, "r");
            if (!fp) continue;
            int match = fscanf(fp, "%31s", name) == 1 && !strcmp(name, role);
            fclose(fp);
            if (!match) continue;
            snprintf(path, 80, "/dev/vport%dp%d", i, nr);
            if (!access(path, F_OK)) return;
        }
        usleep(100000);
    }
    errx(1, "missing %s port", role);
}

// No published offset while the segment names are changing. A reader
// spanning a rotation must retry if the before and after reports differ.
static int start_segment(uint64_t start)
{
    if (start) {
        if (unlink("/run/capture.json")) err(1, "withdraw offsets");
        if (rename("/run/target", "/run/previous")) err(1, "rotate");
    }
    int output = open("/run/target", O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (output < 0) err(1, "capture");
    int status = open("/run/capture.next", O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (status < 0) err(1, "capture report");
    if (dprintf(status, CAPTURE_FORMAT "\n",
                start / SEGMENT, start, start ? start - SEGMENT : 0) < 0 ||
        close(status) || rename("/run/capture.next", "/run/capture.json"))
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

// Keep draining the channel even when the operator is absent. Never
// interpret terminal escape sequences or commands from the target.
static void collect(void)
{
    char data[4096];
    char path[80];
    port(path, 1, "diagnostic");
    uint64_t start = 0;
    size_t used = 0;
    int output = start_segment(start);
#ifndef AOS_FENCE_LAB
    int listener = capture_listener();
#ifdef AOS_PC_ADMIT
    if (mkfifo("/run/pc.request", 0600) ||
        (request_fd = open("/run/pc.request", O_RDWR | O_NONBLOCK)) < 0)
        err(1, "PC request channel");
#endif
#endif
    for (;;) {
#ifdef AOS_PC_ADMIT
        int input = open(path, O_RDWR | O_NONBLOCK);
#else
        int input = open(path, O_RDONLY);
#endif
        if (input < 0) { sleep(1); continue; }
        for (;;) {
#ifndef AOS_FENCE_LAB
            wait_for_input(input, listener);
#endif
            ssize_t n = read(input, data, sizeof data);
            if (n < 0 && errno == EINTR) continue;
            // A host disconnect returns EOF on a still-present virtio port.
            // Closing the guest end can discard buffers from a fast reconnect.
            // Back off while disconnected and reopen only on a read error.
            if (n == 0) { usleep(50000); continue; }
            if (n < 0) break;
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
        }
        close(input);
        sleep(1);
    }
}

int main(void)
{
    if (getpid() != 1) return 1;
    mount_fs("devtmpfs", "/dev");
    if (mkdir("/dev/pts", 0755) && errno != EEXIST) err(1, "devpts");
    mount_fs("devpts", "/dev/pts");
    mount_fs("proc", "/proc");
    mount_fs("sysfs", "/sys");
    setenv("PATH", "/bin", 1);
    run((char *[]){"/bin/busybox", "--install", "-s", "/bin", NULL});
    run((char *[]){"/bin/ifconfig", "lo", "up", NULL});
    run((char *[]){"/bin/ifconfig", "eth0", "10.0.2.15", "netmask", "255.255.255.0", "up", NULL});
    if (access("/bin/aos-node", X_OK) == 0) {
        char path[80];
        port(path, 2, "control");
        if (symlink(path, "/dev/aos-control")) err(1, "control");
    }
    pid_t logger = fork();
    if (logger < 0) err(1, "fork logger");
    if (!logger) { collect(); _exit(1); }
    pid_t server = spawn((char *[]){"/bin/dropbear", "-F", "-E", "-s", "-j",
#ifndef AOS_FENCE_LAB
        "-k", // Only the fence lab uses loopback reverse forwarding.
#else
        "-a", // Honor explicit per-voter loopback binds in the private lab.
#endif
        "-I", "300", "-p", "10.0.2.15:22", "-r", "/etc/hostkey", NULL});
    for (;;) {
        pid_t pid = wait(NULL);
        if (pid == server || pid == logger || (pid < 0 && errno != EINTR))
            reboot(RB_POWER_OFF);
    }
}
