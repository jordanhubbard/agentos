// SPDX-License-Identifier: BSD-2-Clause
// A single request on the private ARM diagnostic port. Never retry an
// uncertain command or guess a sequence after a lost response.
#include <arm_port.h>
#include <err.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <unistd.h>

static uint8_t number(const char *s)
{
    char *end;
    unsigned long n = strtoul(s, &end, 10);
    if (*s < '1' || *s > '9' || *end || n < 1 || n > 255) errx(2, "expected 1..255");
    return n;
}

static uint8_t checksum(const void *bytes, size_t len)
{
    uint8_t result = 0;
    for (size_t i = 0; i < len; i++) result ^= ((const uint8_t *)bytes)[i];
    return result;
}

// The port takes a fresh STATUS snapshot after dispatch. A successful
// START followed by immediate fault retirement cannot confirm a live
// worker. Report that snapshot separately without retrying START.
static int valid_reply(const arm_request_t *req, const arm_reply_t *r)
{
    if (checksum(r, sizeof *r) || r->version != PORT_VERSION || r->seq != req->seq)
        return 0;
    int last_start = req->seq == UINT8_MAX && req->op == START;
    if (r->result != GRANTED && r->result != REFUSED &&
        r->result != INVALID_FRAME && r->result != WRONG_SEQUENCE) return 0;
    if (r->result == INVALID_FRAME || r->result == WRONG_SEQUENCE || last_start) {
        static const uint8_t zero[4][8] = {{0}};
        return r->result != GRANTED &&
               !r->active && !r->epoch && !r->retired &&
               !memcmp(r->counters, zero, sizeof zero);
    }
    if (r->active > SECOND || r->retired > (FIRST | SECOND) ||
        (r->active & r->retired) ||
        r->epoch != 1 + !!(r->retired & FIRST) + !!(r->retired & SECOND))
        return 0;
    if (r->result == REFUSED) return req->op == START || req->op == STOP;
    if (r->result != GRANTED) return 0;
    if (req->op == STATUS) return 1;
    if (req->worker != FIRST && req->worker != SECOND) return 0;
    if (req->op == START && r->active)
        return r->active == req->worker && r->epoch == req->epoch;
    return (req->op == START || req->op == STOP) && !r->active && (r->retired & req->worker) &&
           r->epoch == req->epoch + 1;
}

int main(int argc, char **argv)
{
    arm_request_t req = {.version = PORT_VERSION};
    if (argc == 3 && !strcmp(argv[2], "status")) {
        req.op = STATUS;
    } else if (argc == 5 && (!strcmp(argv[2], "start") || !strcmp(argv[2], "stop"))) {
        req.op = !strcmp(argv[2], "start") ? START : STOP;
        req.worker = number(argv[3]);
        req.epoch = number(argv[4]);
    } else errx(2, "aos-node SEQ status | SEQ start|stop WORKER EPOCH");
    req.seq = number(argv[1]);
    req.check = checksum(&req, sizeof req);
    alarm(4);
    int lock = open("/run/node.lock", O_CREAT | O_RDWR, 0600);
    if (lock < 0 || flock(lock, LOCK_EX | LOCK_NB)) err(1, "operator busy");
    int fd = open("/dev/aos-control", O_RDWR);
    if (fd < 0 || write(fd, &req, sizeof req) != sizeof req) err(1, "control");
    arm_reply_t reply;
    for (size_t pos = 0; pos < sizeof reply;) {
        ssize_t n = read(fd, (char *)&reply + pos, sizeof reply - pos);
        if (n <= 0) errx(1, "incomplete response");
        pos += n;
    }
    if (!valid_reply(&req, &reply))
        errx(1, "invalid response, execution uncertain");
    printf("{\"seq\":%u,\"result\":%u,\"active\":%u,\"epoch\":%u,\"retired\":%u,\"counters\":[",
           reply.seq, reply.result, reply.active, reply.epoch, reply.retired);
    for (unsigned i = 0; i < 4; i++) {
        uint64_t n = 0;
        for (int j = 7; j >= 0; j--) n = (n << 8) | reply.counters[i][j];
        printf("%s%" PRIu64, i ? "," : "", n);
    }
    if (req.op == START && reply.result == GRANTED && !reply.active) {
        puts("],\"retired_on_start\":true}");
        return 4;
    }
    puts("]}");
    return reply.result == GRANTED ? 0 : 3;
}
