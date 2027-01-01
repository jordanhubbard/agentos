// SPDX-License-Identifier: BSD-2-Clause
// Test-only reader. It never stops another process. Its launcher stops
// itself after the readiness handshake. Always resume the exact pidfd.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <err.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

static volatile sig_atomic_t parent_fd = -1;
static void resume(void)
{
    if (parent_fd >= 0)
        syscall(SYS_pidfd_send_signal, parent_fd, SIGCONT, NULL, 0);
}
static void expired(int sig)
{
    resume();
    _exit(128 + sig);
}

static int stopped(const char *path)
{
    char line[256];
    FILE *file = fopen(path, "r");
    if (!file)
        err(1, "status");
    int yes = 0;
    while (fgets(line, sizeof line, file))
        if (!strncmp(line, "State:\tT ", 9))
            yes = 1;
    fclose(file);
    return yes;
}

int main(int argc, char **argv)
{
    pid_t parent = getppid();
    int barrier = argc == 5 && !strcmp(argv[4], "barrier");
    int quarantine = argc == 5 && !strcmp(argv[4], "quarantine");
    if ((!barrier && !quarantine && argc != 4) || parent <= 1 || atoi(argv[1]) != parent ||
        strlen(argv[2]) != 16 || strspn(argv[2], "0123456789abcdef") != 16)
        return 1;
    unsigned port = strtoul(argv[3], NULL, 10);
    if (port < 1024 || port > 65535)
        return 1;
    parent_fd = syscall(SYS_pidfd_open, parent, 0);
    if (parent_fd < 0 || parent != getppid() || atexit(resume) ||
        signal(SIGALRM, expired) == SIG_ERR)
        return 1;
    char path[64];
    snprintf(path, sizeof path, "/proc/%d/status", parent);
    alarm(12);
    puts("ready");
    fflush(stdout);
    while (!stopped(path))
        usleep(10000);
    if (barrier && send(STDIN_FILENO, "!", 1, MSG_NOSIGNAL) != 1)
        err(1, "barrier");
    struct sockaddr_in addr = {
        .sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    unsigned first = 0, last = 0;
    if (quarantine)
        sleep(3);
    do {
        int fd = socket(AF_INET, SOCK_STREAM, 0);
        if (fd < 0 || connect(fd, (void *)&addr, sizeof addr))
            err(1, "connect");
        char buf[64], expected[64];
        ssize_t n = recv(fd, buf, sizeof buf - 1, MSG_WAITALL);
        close(fd);
        if (quarantine) {
            if (n || !stopped(path))
                errx(1, "publication or premature resume");
            puts("stopped withheld");
            return 0;
        }
        if (!n && barrier && !first) {
            usleep(100000);
            continue;
        }
        if (n <= 0)
            errx(1, "no data");
        buf[n] = 0;
        unsigned current;
        if (sscanf(buf, "aos %*16s 2 %u", &current) != 1 || current < last || !current ||
            current >= 8192 ||
            snprintf(expected, sizeof expected, "aos %s 2 %u\n", argv[2], current) != n ||
            memcmp(buf, expected, n) || !stopped(path))
            errx(1, "bad observation");
        if (!first)
            first = current;
        last = current;
        usleep(150000);
    } while (last < first + 6);
    if (!stopped(path))
        errx(1, "premature resume");
    printf("stopped %u %u\n", first, last);
    return 0;
}
