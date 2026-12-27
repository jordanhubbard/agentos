// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <err.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

// Single compare-and-swap. An unknown outcome terminates the caller.
struct fence_txn {
    pid_t pid;
    FILE *reply;
};

// The validator can replace its own decision until its role is revoked.
// Only the independent administrator can attest that retirement completed.
static inline void require_release(FILE *f, const char *id, unsigned port)
{
    fprintf(f, "version(\"release/2\") = \"1\"\n"
               "value(\"release/2\") = \"%s-2-%u-ready\"\n", id, port);
}
static FILE *begin_txn(struct fence_txn *tx)
{
    int in[2], out[2];
    if (pipe(in) || pipe(out))
        err(1, "transaction pipes");
    pid_t pid = fork();
    if (pid < 0)
        err(1, "fork");
    if (!pid) {
        if (dup2(in[0], 0) < 0 || dup2(out[1], 1) < 0)
            _exit(1);
        close(in[0]);
        close(in[1]);
        close(out[0]);
        close(out[1]);
        setenv("ETCDCTL_API", "3", 1);
        execl("/bin/etcdctl", "etcdctl", "--command-timeout=6s",
              "--endpoints=https://127.0.0.1:2379,https://127.0.0.2:2380,https://127.0.0.3:2381",
              "--insecure-transport=false", "--cacert=/etc/member.crt", "--cert=/etc/client.crt",
              "--key=/etc/client.key", "txn", (char *)NULL);
        _exit(1);
    }
    close(in[0]);
    close(out[1]);
    FILE *input = fdopen(in[1], "w");
    FILE *output = fdopen(out[0], "r");
    if (!input || !output)
        err(1, "transaction");
    tx->reply = output;
    tx->pid = pid;
    return input;
}

static int finish_txn_expect(struct fence_txn *tx, FILE *input, const char *expected)
{
    int status;
    FILE *output = tx->reply;
    pid_t pid = tx->pid;
    if (fclose(input))
        err(1, "send");
    char answer[128];
    size_t n = fread(answer, 1, sizeof answer - 1, output);
    if (!feof(output) || ferror(output) || fclose(output) || waitpid(pid, &status, 0) != pid ||
        status != 0)
        errx(1, "unconfirmed permit");
    answer[n] = 0;
    if (n == strlen(expected) && !memcmp(answer, expected, n))
        return 1;
    if (strcmp(answer, "FAILURE\n\n") &&
        strncmp(answer, "FAILURE\n\nowner\n", strlen("FAILURE\n\nowner\n")))
        errx(1, "bad response");
    return 0;
}

static int finish_txn(struct fence_txn *tx, FILE *input)
{
    return finish_txn_expect(tx, input, "SUCCESS\n\nOK\n");
}
