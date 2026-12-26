// SPDX-License-Identifier: BSD-2-Clause
// Linux diagnostic only. Stop the named test board after serial progress.
#define _GNU_SOURCE
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

int main(int argc, char **argv)
{
    if (argc != 3) return 2;
    char *end;
    long id = strtol(argv[1], &end, 10);
    if (*end || id < 2 || id > 4194304) return 2;
    int fd = syscall(SYS_pidfd_open, (int)id, 0);
    if (fd < 0) return 3;
    char path[64], line[4096], expected[4096];
    snprintf(path, sizeof(path), "/proc/%ld/cmdline", id);
    if (snprintf(expected, sizeof(expected), "file:%s", argv[2]) >= (int)sizeof(expected)
        || !strstr(expected, "/_build/evidence/trace-cpu-")
        || !strstr(expected, "/cortex-a76.log")) return 4;
    FILE *cmd = fopen(path, "r");
    if (!cmd) return 5;
    char *arg = NULL;
    size_t cap = 0;
    int index = 0, cpu = 0, serial = 0, stage = 0;
    while (getdelim(&arg, &cap, 0, cmd) > 0) {
        if (!index++ && strcmp(arg, "qemu-system-aarch64")) return 6;
        cpu += !strcmp(arg, "cortex-a76");
        serial += !strcmp(arg, expected);
        stage += !strncmp(arg, "loader,file=/tmp/agentos-trace-", strlen("loader,file=/tmp/agentos-trace-"));
        printf("%s ", arg);
    }
    free(arg);
    fclose(cmd);
    if (cpu != 1 || serial != 1 || stage != 2) return 7;
    FILE *log = fopen(argv[2], "r");
    if (!log) return 8;
    while (fgets(line, sizeof(line), log)) {
        if (strstr(line, "peer 001 status ok")) {
            if (syscall(SYS_pidfd_send_signal, fd, SIGKILL, NULL, 0) != 0) return 9;
            printf("\nstopped private board %ld after peer 001\n", id);
            return 0;
        }
    }
    return 10;
}
