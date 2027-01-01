// SPDX-License-Identifier: BSD-2-Clause
// Export a bounded binary snapshot from a single management boot over ssh -T.
#define _GNU_SOURCE
#include "capture.h"
#include <err.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>
#include <poll.h>
#include <sys/socket.h>
#include <sys/un.h>

// Each snapshot needs a response on its own connection. A past reply or
// a successful connect to the backlog cannot authorize a new snapshot.
static void check_collector(void)
{
    int fd = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
    struct sockaddr_un addr = { .sun_family = AF_UNIX, .sun_path = CAPTURE_SOCKET };
    struct pollfd p = {fd, POLLIN, 0};
    char reply;
    if (fd < 0 || connect(fd, (struct sockaddr *)&addr, sizeof addr) ||
        poll(&p, 1, 1500) != 1 || !(p.revents & POLLIN) ||
        recv(fd, &reply, 1, MSG_TRUNC) != 1 || reply != '!')
        errx(1, "collector unavailable");
    close(fd);
}

static unsigned char data[2 * SEGMENT];

static int read_segment(const char *path, unsigned char *dest, size_t limit)
{
    int fd = open(path, O_RDONLY | O_NONBLOCK | O_NOFOLLOW);
    if (fd < 0) return -1;
    struct stat st;
    int length = -1;
    if (!fstat(fd, &st) && S_ISREG(st.st_mode) && st.st_size >= 0 &&
        (uint64_t)st.st_size <= limit) {
        // The collector only appends. Freeze the prefix before reading.
        size_t done = 0;
        while (done < (size_t)st.st_size) {
            ssize_t n = read(fd, dest + done, st.st_size - done);
            if (n < 0 && errno == EINTR) continue;
            if (n <= 0) break;
            done += n;
        }
        if (done == (size_t)st.st_size) length = (int)done;
    }
    close(fd);
    return length;
}

static int snapshot(int fd, const char *boot, const uint64_t *cursor)
{
    struct stat before, after;
    unsigned char report[192] = {0};
    if (fstat(fd, &before) || !S_ISREG(before.st_mode) || before.st_size <= 0 ||
        (size_t)before.st_size >= sizeof report ||
        read(fd, report, sizeof report) != before.st_size)
        return -1;
    errno = 0;
    uintmax_t count = strtoumax((char *)report + strlen(CAPTURE_PREFIX), NULL, 10);
    if (errno || count > UINT64_MAX / SEGMENT) return -1;
    uint64_t start = count * SEGMENT;
    size_t previous = count ? SEGMENT : 0;
    char canonical[192];
    int size = snprintf(canonical, sizeof canonical, CAPTURE_FORMAT "\n",
                        (uint64_t)count, start, start - previous);
    if (size != before.st_size || memcmp(report, canonical, size)) return -1;
    if (previous && read_segment(CAPTURE_PATH("previous"), data, SEGMENT) != SEGMENT) return -1;
    int length = read_segment(CAPTURE_PATH("target"), data + previous, SEGMENT);
    if (length < 0 || (uint64_t)length > UINT64_MAX - start) return -1;
    // PID 1 unlinks the report before rotating. Holding its descriptor
    // prevents reuse of that inode while we check the published name.
    if (lstat(CAPTURE_PATH("capture.json"), &after) || before.st_dev != after.st_dev ||
        before.st_ino != after.st_ino) return -1;

    check_collector();
#ifdef AOS_USB_CONSOLE
    // Never label new bytes with a pre-restart cursor.
    unsigned char current[38];
    if (read_segment(USB_SESSION, current, sizeof current) != 37 ||
        memcmp(current, boot, 36) || current[36] != 10)
        errx(1, "collector changed");
#endif
    canonical[size - 1] = 0;
    uint64_t first = start - previous;
    uint64_t end = start + length;
    uint64_t offset = first;
    int header;
    if (cursor) {
        if (*cursor > end) errx(1, "cursor beyond console end");
        if (*cursor > first) offset = *cursor;
        header = printf("{\"schema\":2,\"boot_id\":\"%s\",\"offset\":%" PRIu64
                        ",\"skipped\":%" PRIu64 ",\"length\":%" PRIu64 ",\"capture\":%s}\n",
                        boot, offset, offset - *cursor, end - offset, canonical);
    } else {
        header = printf("{\"schema\":1,\"boot_id\":\"%s\",\"length\":%" PRIu64 ",\"capture\":%s}\n",
                        boot, end - first, canonical);
    }
    size_t bytes = end - offset;
    if (header < 0 || fwrite(data + (offset - first), 1, bytes, stdout) != bytes ||
        fflush(stdout))
        err(1, "snapshot output");
    return 0;
}

int main(int argc, char **argv)
{
#ifdef AOS_USB_CONSOLE
    const char *serial = NULL, *directory = "/run";
    if (argc >= 4 && !strcmp(argv[1], "--usb")) {
        directory = usb_directory(argv[2]);
        serial = argv[3];
        if (!directory || !usb_serial_valid(serial)) errx(1, "invalid USB selector");
        argc -= 3;
        argv += 3;
    }
    if (chdir(directory)) err(1, "console directory");
#endif
    if ((argc != 1 && argc != 3) || isatty(STDOUT_FILENO))
        errx(1, "use ssh -T and redirect stdout: aos-capture [BOOT_ID OFFSET]");
#ifdef AOS_USB_CONSOLE
    FILE *fp = fopen(USB_SESSION, "r");
#else
    FILE *fp = fopen("/proc/sys/kernel/random/boot_id", "r");
#endif
    char boot[38];
    if (!fp || !fgets(boot, sizeof boot, fp) || fclose(fp) ||
        strspn(boot, "0123456789abcdef-") != 36 || boot[36] != '\n')
        errx(1, "missing boot ID");
    boot[36] = 0;
#ifdef AOS_USB_CONSOLE
    // Read the identity after the session token. snapshot() checks the
    // token again before publishing, including across collector restarts.
    unsigned char label[65];
    if (serial && (read_segment(USB_SERIAL, label, sizeof label) != (int)strlen(serial) ||
                   memcmp(label, serial, strlen(serial))))
        errx(1, "different USB adapter");
#endif
    uint64_t offset = 0;
    if (argc == 3) {
        if (strcmp(argv[1], boot)) errx(1, "different management boot");
        const char *s = argv[2];
        if (!*s || (*s == '0' && s[1]) || s[strspn(s, "0123456789")])
            errx(1, "expected canonical decimal offset");
        errno = 0;
        uintmax_t value = strtoumax(s, NULL, 10);
        if (errno || value > UINT64_MAX) errx(1, "offset overflow");
        offset = value;
    }
    for (int attempt = 0; attempt < 8; ++attempt) {
        int fd = open(CAPTURE_PATH("capture.json"), O_RDONLY | O_NONBLOCK | O_NOFOLLOW);
        if (fd >= 0) {
            int status = snapshot(fd, boot, argc == 3 ? &offset : NULL);
            close(fd);
            if (!status) return 0;
        }
        usleep(10000);
    }
    errx(1, "no consistent console snapshot");
}
