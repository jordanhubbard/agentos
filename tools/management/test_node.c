// SPDX-License-Identifier: BSD-2-Clause
// Exercise the same decoder used by the statically linked SSH helper.
#define main node_cli_main
#include "node.c"
#undef main
#include <assert.h>
#include <sys/wait.h>

static void invoke(int expected, const char *output)
{
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        assert(freopen(output, "w", stdout));
        char *args[] = {"aos-node", "1", "status", NULL};
        exit(run_node(3, args, "lock", "wire"));
    }
    int status;
    assert(waitpid(child, &status, 0) == child);
    assert(WIFEXITED(status) && WEXITSTATUS(status) == expected);
}

static void exchanges(void)
{
    char tmp[] = "./exchange.XXXXXX";
    assert(mkdtemp(tmp) && !chdir(tmp));
    invoke(1, "/dev/null"); // Missing port leaves the channel usable.
    int guard = open("lock", O_RDWR);
    assert(guard >= 0 && !flock(guard, LOCK_EX));
    int fd = open("wire", O_CREAT | O_RDWR, 0600);
    assert(fd >= 0);
    invoke(1, "/dev/null");
    assert(lseek(fd, 0, SEEK_END) == 0 && !flock(guard, LOCK_UN));
    arm_reply_t reply = {.version=1, .seq=1, .result=GRANTED, .epoch=1};
    reply.check = checksum(&reply, sizeof reply);
    const off_t offset = sizeof(arm_request_t);
    assert(pwrite(fd, &reply, sizeof reply, offset) == sizeof reply);
    invoke(0, "/dev/null");
    invoke(0, "/dev/null");
    for (unsigned i = 0; i < 3; i++) {
        // Fresh fixture for each independent failure.
        assert(!ftruncate(guard, 0));
        size_t n = sizeof reply - (i == 0);
        reply.check ^= i == 1;
        assert(!ftruncate(fd, 0) && pwrite(fd, &reply, n, offset) == (ssize_t)n);
        reply.check ^= i == 1;
        invoke(1, i == 2 ? "/dev/full" : "/dev/null");
        assert(lseek(guard, 0, SEEK_END) == 1);
        // Even a valid delayed reply must not permit another write.
        uint64_t prefix = UINT64_MAX;
        assert(pwrite(fd, &prefix, sizeof prefix, 0) == offset);
        assert(pwrite(fd, &reply, sizeof reply, offset) == sizeof reply);
        invoke(1, "/dev/null");
        assert(pread(fd, &prefix, sizeof prefix, 0) == offset && prefix == UINT64_MAX);
    }
    close(fd);
    close(guard);
    assert(!unlink("lock") && !unlink("wire") && !chdir("..") && !rmdir(tmp));
    puts("PASS: port open, busy lock, success, truncation, checksum, output failure and blocked resend");
}


static int accepts(arm_request_t q, arm_reply_t r)
{
    r.check = 0;
    r.check = checksum(&r, sizeof r);
    return valid_reply(&q, &r);
}

int main(void)
{
    exchanges();
    arm_request_t q = {.version = 1, .seq = 1, .op = STATUS};
    arm_reply_t r = {.version = 1, .seq = 1, .result = GRANTED, .epoch = 1};
    // Enumerate exactly the snapshots reachable in either retirement order.
    unsigned count = 0;
    for (unsigned mask = 0; mask < 5; mask++)
        for (unsigned active = 0; active < 5; active++)
            for (unsigned epoch = 0; epoch < 5; epoch++) {
                arm_reply_t s = r;
                s.retired = mask;
                s.active = active;
                s.epoch = epoch;
                int allowed = (mask == 0 && epoch == 1 && active <= 2) ||
                              (mask == 1 && epoch == 2 && (active == 0 || active == 2)) ||
                              (mask == 2 && epoch == 2 && (active == 0 || active == 1)) ||
                              (mask == 3 && epoch == 3 && active == 0);
                assert(accepts(q, s) == allowed);
                count += allowed;
            }
    assert(count == 8);
    r.check = checksum(&r, sizeof r);
    assert(valid_reply(&q, &r));
    r.check ^= 1;
    assert(!valid_reply(&q, &r));
    r.seq++;
    assert(!accepts(q, r));
    r.seq--;
    r.version++;
    assert(!accepts(q, r));
    r.version--;
    for (unsigned code = 0; code <= UINT8_MAX; ++code) {
        r.result = code;
        assert(accepts(q, r) == (code == GRANTED));
    }
    r.result = GRANTED;
    q.op = START;
    q.worker = FIRST;
    q.epoch = 1;
    r.active = SECOND;
    assert(!accepts(q, r));
    r.active = FIRST;
    assert(accepts(q, r));
    q.epoch = 2;
    assert(!accepts(q, r));
    q.epoch = 1;
    r.active = 0;
    r.retired = FIRST;
    r.epoch = 2;
    assert(accepts(q, r)); // Already retired before snapshot
    r.retired = SECOND;
    assert(!accepts(q, r));
    r.retired = FIRST;
    q.op = STOP;
    assert(accepts(q, r));
    q.worker = SECOND;
    assert(!accepts(q, r));
    q.worker = FIRST;
    q.epoch = 255;
    assert(!accepts(q, r));
    q.epoch = 1;
    q.seq = r.seq = UINT8_MAX;
    assert(accepts(q, r));
    q.op = START;
    r.result = REFUSED;
    assert(!accepts(q, r));
    r.retired = r.epoch = 0;
    assert(accepts(q, r));
    r.result = GRANTED;
    assert(!accepts(q, r));
    q.seq = r.seq = 2;
    for (unsigned code = INVALID_FRAME; code <= WRONG_SEQUENCE; ++code) {
        r.result = code;
        assert(accepts(q, r));
        for (unsigned i = 0; i < sizeof r.counters; ++i) {
            r.counters[i/8][i%8] = 1;
            assert(!accepts(q, r));
            r.counters[i/8][i%8] = 0;
        }
    }
    puts("PASS: eight reachable states, result codes, request binding, final slot and error payloads");
}
