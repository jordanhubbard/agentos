// SPDX-License-Identifier: BSD-2-Clause
// One operator-authorized challenge echo on a private QEMU link.
// The console is a diagnostic witness, never an authorization source.
#define _GNU_SOURCE
#include <pc99_admit.h>
#include <err.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static char logbuf[65537];
static const char prompt[] = "[rt] PC99 admission challenge=0x";
static const char grant[] = "[rt] PC99 admission granted\n";
static const char *const required[] = {
    grant, "[rt] PC99 survivor page ready\n",
    "[rt] PC99 deleted slot retry reported InvalidCapability\n",
    "[rt] PC99 unmapped user write denied\n",
    "[rt] PC99 survivor calls=32 page intact suspended slots removed unmapped\n",
    "[rt] PC99 IPC unavailable=32 version=32 range=64 client suspended endpoints removed\n",
    "[rt] display marker written\n", "[rt] parking on fault_ep\n"
};


static const char verified[] = "[rt] boot manifest OK: signature verified\n";
static const char started[] = "[rt] pd started ok\n";

static unsigned starts_before(const char *end)
{
    unsigned count = 0;
    const char *s = logbuf;
    while ((s = strstr(s, started)) && s < end) {
        ++count;
        s += strlen(started);
    }
    return count;
}

// Recheck the entire prefix even on the final snapshot. A replacement
// console or a second boot must not complete a pending request.
static int valid_console(uint64_t *tick, int complete)
{
    const char *v = strstr(logbuf, verified), *s = strstr(logbuf, prompt);
    if (!v || !s || v >= s || strstr(v + 1, verified) || strstr(s + 1, prompt) ||
        starts_before(v) || starts_before(s) != 5) return 0;
    s += strlen(prompt);
    uint64_t observed;
    if (strspn(s, "0123456789abcdef") != 16 || s[16] != '\n' ||
        sscanf(s, "%" SCNx64, &observed) != 1 || !observed) return 0;
    s += 17;
    for (size_t i = 0; i < sizeof required / sizeof required[0]; ++i) {
        const char *p = strstr(logbuf, required[i]);
        if (!complete) {
            if (p) return 0;
            continue;
        }
        if (!p || p < s || p[-1] != '\n' || strstr(p + 1, required[i]) ||
            starts_before(p) != (i ? 7u : 5u)) return 0;
        s = p + strlen(required[i]);
    }
    if (*s) return 0;
    if (complete) return *tick == observed;
    *tick = observed;
    return 1;
}
static void snapshot(void)
{
    int fd = open("/run/target", O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
    struct stat st;
    if (fd < 0 || fstat(fd, &st) || !S_ISREG(st.st_mode) ||
        st.st_size < 0 || (size_t)st.st_size >= sizeof logbuf ||
        read(fd, logbuf, st.st_size) != st.st_size)
        errx(1, "invalid PC console");
    close(fd);
    size_t n = 0;
    for (off_t i = 0; i < st.st_size; ++i)
        if (logbuf[i] != '\r') logbuf[n++] = logbuf[i] ? logbuf[i] : ' ';
    logbuf[n] = 0;
    if (strstr(logbuf, "PC99 admission refused") || strstr(logbuf, "PC99 admission expired") ||
        strstr(logbuf, "service report rejected") || strstr(logbuf, "[rt] FAULT"))
        errx(1, "PC admission failed");
}

enum { ID_LEN = 32, CLAIM_LEN = ID_LEN + 16 };
static const char claim_path[] = "/run/pc.claim";

static int hex_id(const char *id)
{
    return strlen(id) == ID_LEN && strspn(id, "0123456789abcdef") == ID_LEN;
}

static int read_claim(int fd, const char *id, uint64_t *tick)
{
    struct stat st;
    char data[CLAIM_LEN + 1];
    if (fd < 0 || fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_size != CLAIM_LEN ||
        read(fd, data, sizeof data) != CLAIM_LEN || memcmp(data, id, ID_LEN)) return 0;
    data[CLAIM_LEN] = 0;
    return strspn(data + ID_LEN, "0123456789abcdef") == 16 &&
           sscanf(data + ID_LEN, "%" SCNx64, tick) == 1 && *tick;
}

static int report(const char *id, uint64_t tick)
{
    if (!valid_console(&tick, 1)) errx(1, "invalid PC completion");
    printf("{\"request\":\"%s\",\"challenge\":%" PRIu64 ",\"calls\":32,\"retired\":true}\n", id, tick);
    return fflush(stdout) || ferror(stdout);
}

int main(int argc, char **argv)
{
    if (argc != 3 || !hex_id(argv[2])) errx(2, "expected aos-pc submit|inspect REQUEST");
    const char *id = argv[2];
    alarm(13);
    uint64_t tick = 0;
    if (!strcmp(argv[1], "inspect")) {
        int fd = open(claim_path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK);
        if (!read_claim(fd, id, &tick)) errx(1, "PC claim unconfirmed");
        close(fd);
        snapshot();
        return report(id, tick);
    }
    if (strcmp(argv[1], "submit")) errx(2, "unknown PC operation");
    int claim = open(claim_path, O_WRONLY | O_CREAT | O_EXCL, 0600);
    if (claim < 0) err(1, "PC admission unavailable");
    for (;;) {
        snapshot();
        char *s = strstr(logbuf, prompt);
        if (s && strchr(s, '\n')) {
            if (!valid_console(&tick, 0)) errx(1, "invalid PC prompt");
            break;
        }
        usleep(20000);
    }
    unsigned char frame[PC99_ADMIT_BYTES];
    for (unsigned i = 0; i < sizeof frame; ++i) frame[i] = pc99_admit_byte(tick, i);
    int fd = open("/run/pc.request", O_WRONLY | O_NONBLOCK | O_NOFOLLOW);
    if (fd < 0 || write(fd, frame, sizeof frame) != sizeof frame)
        err(1, "PC request uncertain");
    close(fd);
    // Empty or partial claims block reuse but cannot confirm a submission.
    char record[CLAIM_LEN + 1];
    if (snprintf(record, sizeof record, "%s%016" PRIx64, id, tick) != CLAIM_LEN ||
        write(claim, record, CLAIM_LEN) != CLAIM_LEN || close(claim))
        errx(1, "PC request uncertain");
    for (;;) {
        usleep(20000);
        snapshot();
        if (strstr(logbuf, "[rt] parking on fault_ep\n")) break;
    }
    return report(id, tick);
}
