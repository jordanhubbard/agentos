// SPDX-License-Identifier: BSD-2-Clause
// Disposable fence lab only. Publish progress only after syncing a sector.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <err.h>
#include <fcntl.h>
#include <linux/fs.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

enum { SECTOR = 512, COUNT = 8192 };

static void record(char *buf, unsigned seq, char epoch, const char *id)
{
    memset(buf, 0, SECTOR);
    snprintf(buf, SECTOR, "aos %s %c %u\n", id, epoch, seq);
}

#include "fence_txn.h"

// Consume a single start in this VM, before opening its volume. The
// loopback tunnel carries the mTLS connection only during admission.
static int transact(const char *id, char epoch, unsigned service, int arbiter)
{
    struct fence_txn tx;
    FILE *input = begin_txn(&tx);
    if (arbiter) {
        // Only the arbiter credential can publish ownership. A controller
        // may propose its own epoch but cannot supply the transaction.
        fprintf(input, "value(\"intent/%c\") = \"%s-%c-%u\"\n", epoch, id, epoch, service);
        if (epoch == '1')
            fputs("version(\"owner\") = \"0\"\n", input);
        else
            fprintf(input, "value(\"owner\") = \"%s-1\"\nvalue(\"start/1\") = \"%s-1\"\n", id, id);
    } else {
        fprintf(input, "value(\"owner\") = \"%s-%c\"\n", id, epoch);
    }
    fprintf(input, "version(\"start/%c\") = \"0\"\n", epoch);
    if (epoch == '2') {
#ifdef AOS_LIVE_VALIDATION
        require_release(input, id, service);
        fprintf(input, "version(\"validation/2\") = \"1\"\n"
                       "value(\"validation/2\") = \"%s-2-%u-ready\"\n", id, service);
#endif
        fprintf(input, "value(\"storage\") = \"%s-1-beta\"\n", id);
        fprintf(input, "value(\"network\") = \"%s-1-beta-%u\"\n", id, service);
    }
    if (arbiter)
        fprintf(input, "\nput owner %s-%c\n\nget owner\n\n", id, epoch);
    else
        fprintf(input, "\nput start/%c %s-%c\n\nget owner\n\n", epoch, id, epoch);
    return finish_txn(&tx, input);
}

int main(int argc, char **argv)
{
    if ((argc != 4 && argc != 5) || strlen(argv[1]) != 16 ||
        strspn(argv[1], "0123456789abcdef") != 16 ||
        !argv[3][0] || strlen(argv[3]) > 5 || strspn(argv[3], "0123456789") != strlen(argv[3]) ||
        (strcmp(argv[2], "1") && strcmp(argv[2], "2"))) return 1;
    unsigned service = strtoul(argv[3], NULL, 10);
    if (service < 1024 || service > 65535) return 1;
    const char *id = argv[1];
    char epoch = argv[2][0], buf[SECTOR], expected[SECTOR];
    if (argc == 5 && epoch == '2' &&
        (!strcmp(argv[4], "live-owner") || !strcmp(argv[4], "live-start"))) {
        int arbiter = !strcmp(argv[4], "live-owner");
        char token;
        puts("prepared");
        fflush(stdout);
        if (arbiter) {
            if (read(0, &token, 1) != 1 || token != '?' || transact(id, epoch, service, 1))
                return 1;
            puts("partial refused");
            fflush(stdout);
        }
        if (read(0, &token, 1) != 1)
            return 1;
        if (arbiter && token == '?') {
            if (transact(id, epoch, service, 1))
                return 1;
            puts("unretired refused");
            return 0;
        }
        if (token != '!' || !transact(id, epoch, service, arbiter))
            return 1;
        if (arbiter) {
            puts("ownership committed");
            return 0;
        }
        execl("/bin/aos-custody", "aos-custody", "writer", argv[1], argv[2], (char *)NULL);
        err(1, "live writer unavailable");
    }
    int pending = argc == 5 && !strcmp(argv[4], "wait-start") && epoch == '2';
    int remote = pending || (argc == 5 && !strcmp(argv[4], "remote"));
    if (argc == 5 && !remote) {
        int wait = !strcmp(argv[4], "await");
        if (!strcmp(argv[4], "armed") && epoch == '2') {
            puts("armed");
            fflush(stdout);
            char barrier;
            if (read(0, &barrier, 1) != 1 || barrier != '!') return 1;
        } else if (!wait && strcmp(argv[4], "decide")) return 1;
        for (unsigned i = 0; i < 80; ++i) {
            if (transact(id, epoch, service, 1)) {
                puts("ownership committed");
                return 0;
            }
            if (!wait) {
                puts("ownership refused");
                return 0;
            }
            if (!i) {
                puts("ownership pending");
                fflush(stdout);
            }
            usleep(250000);
        }
        errx(1, "ownership deadline");
    }
    for (unsigned i = 0; !transact(id, epoch, service, 0); ++i) {
        if (!pending) {
            puts("start refused");
            return 0;
        }
        if (!i) {
            puts("start pending");
            fflush(stdout);
        }
        if (i >= 79) errx(1, "start deadline");
        usleep(250000);
    }
    if (remote) {
        execl("/bin/aos-custody", "aos-custody", "writer", argv[1], argv[2], (char *)NULL);
        err(1, "remote writer unavailable");
    }
    char serial[32];
    FILE *s = fopen("/sys/block/vda/serial", "r");
    if (!s || fscanf(s, "%31s", serial) != 1 || strcmp(serial, id)) errx(1, "wrong volume");
    fclose(s);
    int disk = open("/dev/vda", O_RDWR | O_EXCL | O_DSYNC);
    uint64_t size;
    if (disk < 0 || ioctl(disk, BLKGETSIZE64, &size) || size != COUNT*SECTOR)
        err(1, "exclusive disk");
    // Never fill a hole over a damaged or previously used suffix.
    unsigned seq = 0;
    static char history[COUNT][SECTOR];
    if (pread(disk, history, sizeof history, 0) != sizeof history) err(1, "read");
    for (unsigned i = 0; i < COUNT; ++i) {
        if (!memcmp(history[i], (char[SECTOR]){0}, SECTOR)) continue;
        record(expected, i, '1', id);
        if (i != seq || epoch != '2' || memcmp(history[i], expected, SECTOR))
            errx(1, "invalid history");
        ++seq;
    }
    if (seq == COUNT || (epoch == '2' && !seq)) errx(1, "no handoff");
    int fd = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK, 0);
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_port=htons(8181)};
    if (!inet_aton("10.0.3.15", &addr.sin_addr) || bind(fd, (void *)&addr, sizeof addr)
        || listen(fd, 4)) err(1, "service");
    puts("start permitted");
    fflush(stdout);
    if (daemon(0, 0)) err(1, "daemon");
    for (; seq < COUNT; ++seq) {
        record(buf, seq, epoch, id);
        if (pwrite(disk, buf, SECTOR, seq * SECTOR) != SECTOR || fdatasync(disk)) return 1;
        struct pollfd p = {.fd=fd, .events=POLLIN};
        if (poll(&p, 1, 200) > 0) {
            int client = accept4(fd, NULL, NULL, SOCK_NONBLOCK);
            if (client >= 0) {
                (void)send(client, buf, strlen(buf), MSG_NOSIGNAL);
                close(client);
            }
        }
    }
    return 1;
}
