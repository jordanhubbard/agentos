// SPDX-License-Identifier: BSD-2-Clause
// Disposable FreeBSD VM PID 1. No network, guest login or writable disk.
#include <sys/types.h>
#include <sys/stat.h>
#include <sys/mount.h>
#include <sys/reboot.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include <unistd.h>

static int exercise(const char *name) {
    int status;
    pid_t child = fork();
    if (child == 0) {
        if (setgroups(0, NULL) || setgid(65534) || setuid(65534))
            _exit(125);
        int input = open("/dev/null", O_RDONLY);
        if (input < 0 || dup2(input, 0) < 0)
            _exit(124);
        close(input);
        dprintf(2, "SDK %s uid=%u\n", name, getuid());
        if (!strcmp(name, "/sample_host")) {
            int out = open("/tmp/plain", O_WRONLY | O_CREAT | O_EXCL, 0600);
            if (out < 0 || dup2(out, 1) < 0)
                _exit(126);
            close(out);
        }
        execl(name, name, NULL);
        _exit(127);
    }
    if (child < 0 || waitpid(child, &status, 0) != child)
        return 1;
    printf("SDK %s status=%d\n", name, status);
    return status != 0;
}

#define STR(s) {(void *)(s), sizeof(s)}
int main(void) {
    if (getpid() != 1)
        return 1;
    int fd = open("/dev/console", O_RDWR);
    if (fd < 0)
        goto finish;
    for (int i = 0; i < 3; ++i)
        if (dup2(fd, i) < 0)
            goto finish;
    if (fd > 2)
        close(fd);
    setbuf(stdout, NULL);
    struct iovec tmp[] = {STR("fstype"), STR("tmpfs"), STR("fspath"), STR("/tmp"), STR("from"), STR("tmpfs")};
    if (nmount(tmp, 6, 0) || chmod("/tmp", 01777)) {
        perror("tmpfs");
        goto finish;
    }
    int failed = exercise("/davisual_test");
    failed |= exercise("/gfx_test");
    failed |= exercise("/sample_host");
    FILE *plain = fopen("/tmp/plain", "r");
    char text[128] = {0};
    const char expected[] = "Daemonarchy visual SDK\nRun this in a color terminal to see the animation.\n";
    if (!plain || fread(text, 1, sizeof text, plain) != sizeof expected - 1 ||
        ferror(plain) || memcmp(text, expected, sizeof expected - 1))
        failed = 1;
    else
        printf("plain matches %zu bytes\n", sizeof expected - 1);
    failed |= exercise("/terminal");
    printf("SDK suite %s\n", failed ? "FAIL" : "PASS");
finish:
    reboot(RB_POWEROFF);
    for (;;)
        pause();
}
