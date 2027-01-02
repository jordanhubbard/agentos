// SPDX-License-Identifier: BSD-2-Clause
// Exercise the same decoder used by the statically linked SSH helper.
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <signal.h>
#include <time.h>
static volatile sig_atomic_t caught;
static void interrupt(int sig) { caught = sig; }
static int reject_clock;
static int premature, interrupted;
static struct timespec original;
static inline int test_sleep(clockid_t clock, int flags, const struct timespec *t, struct timespec *left)
{
    if (reject_clock) return EINVAL;
    if (premature) return 0;
    if (clock != CLOCK_MONOTONIC || flags != TIMER_ABSTIME) return EINVAL;
    if (interrupted && (original.tv_sec != t->tv_sec || original.tv_nsec != t->tv_nsec))
        return EINVAL;
    original = *t;
    int rc = clock_nanosleep(clock, flags, t, left);
    if (rc == EINTR) interrupted++;
    return rc;
}
#define clock_nanosleep test_sleep
#define main node_cli_main
#include "node.c"
#undef main
#undef clock_nanosleep
#include <assert.h>
#include <sys/wait.h>
#include <sys/socket.h>

static void invoke(int expected, const char *output)
{
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        assert(freopen(output, "w", stdout));
        char *args[] = {"aos-node", "1", "status", NULL};
        exit(run_node(3, args, "lock", "wire", "claim", "short"));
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

// Wire-level component test. The paired QEMU test supplies real responses.
enum scenario { CLEAN, STALE, FLAT, REGRESS, FOREIGN, UNSTABLE, SHORT, INTERRUPT, CLOCK_ERROR, EARLY, NO_SERVICE, EXTRA_SERVICE };
#define JOB_ID "fedcba9876543210fedcba9876543210"
static void inspect_case(char *id, int expected, const char *receipt)
{
    int output[2];
    assert(!pipe(output) && !fflush(stdout));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        close(output[0]);
        assert(dup2(output[1], STDOUT_FILENO) == STDOUT_FILENO);
        close(output[1]);
        char *args[] = {"aos-node", "inspect", id, NULL};
        exit(run_node(3, args, "guard", "absent-port", "claim", "short"));
    }
    close(output[1]);
    int status;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == expected);
    char data[256];
    ssize_t size = read(output[0], data, sizeof data);
    assert(size == (ssize_t)strlen(receipt) && !memcmp(data, receipt, size));
    close(output[0]);
}

static void erase_service(arm_reply_t replies[6])
{
    for (unsigned i = 0; i < 6; ++i) {
        arm_reply_t *r = &replies[i];
        memset(r->counters[2], 0, sizeof r->counters[2]);
        r->check = 0;
        r->check = checksum(r, sizeof *r);
    }
    const char *reason = progress_error(replies);
    assert(reason && !strcmp(reason, "service"));
}

static void inspect_cases(int fd, const char *receipt)
{
    progress_claim_t saved;
    assert(pread(fd, &saved, sizeof saved, 0) == sizeof saved && !progress_error(saved.replies));
    inspect_case(JOB_ID, 1, "");
    int guard = open("guard", O_CREAT | O_EXCL | O_RDWR, 0600);
    assert(guard >= 0);
    inspect_case(JOB_ID, 0, receipt);
    inspect_case(JOB_ID, 0, receipt);
    inspect_case("eedcba9876543210fedcba9876543210", 1, "");
    inspect_case("bad", 2, "");
    assert(!flock(guard, LOCK_EX));
    inspect_case(JOB_ID, 1, "");
    assert(!flock(guard, LOCK_UN) && !ftruncate(guard, 1));
    inspect_case(JOB_ID, 1, "");
    assert(lseek(guard, 0, SEEK_END) == 1 && !ftruncate(guard, 0));
    for (unsigned i = 0; i < 6; ++i) {
        progress_claim_t bad = saved;
        bad.replies[i].check ^= 1;
        assert(progress_error(bad.replies));
        bad.replies[i].active ^= 1;
        assert(!checksum(&bad.replies[i], sizeof(arm_reply_t)));
        assert(progress_error(bad.replies));
        assert(pwrite(fd, &bad, sizeof bad, 0) == sizeof bad);
        inspect_case(JOB_ID, 1, "");
    }
    // Valid checksum, monotonic counts, stable STOP, no matching service work.
    progress_claim_t forged = saved;
    erase_service(forged.replies);
    assert(pwrite(fd, &forged, sizeof forged, 0) == sizeof forged);
    inspect_case(JOB_ID, 1, "");
    assert(pwrite(fd, &saved, sizeof saved, 0) == sizeof saved);
    assert(!ftruncate(fd, sizeof saved + 1));
    inspect_case(JOB_ID, 1, "");
    assert(!ftruncate(fd, sizeof saved - 1));
    inspect_case(JOB_ID, 1, "");
    assert(!unlink("claim") && !mkfifo("claim", 0600));
    inspect_case(JOB_ID, 1, "");
    close(guard);
    assert(!unlink("guard"));
    puts("PASS: read-only Arm recovery, lock, lengths, ID and six altered replies");
}

static void short_cases(void)
{
    progress_claim_t job;
    uint64_t ns;
    assert(read_short("short", JOB_ID, &job, &ns));
    assert(ns >= 500000000 && count(&job.replies[3], 0) == 3840);
    assert(!read_short("short", "00000000000000000000000000000000", &job, &ns));
    int fd = open("short", O_RDWR);
    struct stat st;
    short_record_t original;
    assert(fd >= 0 && !fstat(fd, &st) && !(st.st_mode & 077));
    assert(read(fd, &original, sizeof original) == sizeof original);
    save_short("short", &job, 8000000000ULL);
    uint64_t repeated;
    assert(read_short("short", JOB_ID, &job, &repeated) && repeated == ns);
    for (unsigned i = 0; i < 6; ++i) {
        short_record_t bad = original;
        bad.job.replies[i].seq ^= 1;
        bad.job.replies[i].check ^= 1;
        assert(pwrite(fd, &bad, sizeof bad, 0) == sizeof bad);
        assert(!read_short("short", JOB_ID, &job, &ns));
    }
    for (unsigned i = 0; i < 2; ++i) {
        short_record_t bad = original;
        uint64_t duration = i ? 10000000000ULL : 499999999;
        memcpy(bad.duration, &duration, sizeof duration);
        assert(pwrite(fd, &bad, sizeof bad, 0) == sizeof bad);
        assert(!read_short("short", JOB_ID, &job, &ns));
    }
    // A well-formed successful transcript cannot serve as a short refusal.
    short_record_t success = original;
    success.job.replies[3].counters[0][1] = 16;
    success.job.replies[3].counters[2][1] = 16;
    success.job.replies[3].check = 0;
    success.job.replies[3].check = checksum(&success.job.replies[3], sizeof(arm_reply_t));
    assert(!progress_error(success.job.replies));
    assert(pwrite(fd, &success, sizeof success, 0) == sizeof success);
    assert(!read_short("short", JOB_ID, &job, &ns));
    assert(pwrite(fd, &original, sizeof original, 0) == sizeof original);
    assert(!ftruncate(fd, sizeof original + 1) && !read_short("short", JOB_ID, &job, &ns));
    assert(!ftruncate(fd, sizeof original - 1) && !read_short("short", JOB_ID, &job, &ns));
    assert(!close(fd) && !unlink("short") && !mkfifo("short", 0600));
    assert(!read_short("short", JOB_ID, &job, &ns));
    assert(!unlink("short") && !symlink("claim", "short"));
    assert(!read_short("short", JOB_ID, &job, &ns));
    assert(!unlink("short"));
    puts("PASS: short evidence bound to request, six frames, interval and file shape");
}

static void job_exchange(enum scenario mode)
{
    int claim = open("claim", O_CREAT | O_EXCL | O_RDWR, 0600);
    assert(claim >= 0);
    int wire[2], output[2], errors[2];
    assert(!pipe(errors));
    assert(!socketpair(AF_UNIX, SOCK_SEQPACKET, 0, wire) && !pipe(output));
    assert(!fflush(stdout));
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        close(errors[0]);
        assert(dup2(errors[1], STDERR_FILENO) == STDERR_FILENO);
        close(errors[1]);
        close(wire[0]);
        close(output[0]);
        assert(dup2(output[1], STDOUT_FILENO) == STDOUT_FILENO);
        close(output[1]);
        if (mode == INTERRUPT) {
            assert(!setenv("AOS_PROGRESS_TIMING", "1", 1));
            struct sigaction action = { .sa_handler = interrupt };
            assert(!sigemptyset(&action.sa_mask) && !sigaction(SIGUSR1, &action, NULL));
        }
        reject_clock = mode == CLOCK_ERROR;
        premature = mode == EARLY;
        alarm(5);
        progress(wire[1], claim, JOB_ID, "short");
        if (mode == INTERRUPT) assert(caught == SIGUSR1 && interrupted == 1);
        exit(0);
    }
    close(output[1]);
    close(errors[1]);
    close(wire[1]);
    struct timespec begin = {0}, end;
    for (unsigned seq = 1; seq <= 6; ++seq) {
        arm_request_t req;
        assert(read(wire[0], &req, sizeof req) == sizeof req);
        unsigned op = seq == 2 ? START : seq == 5 ? STOP : STATUS;
        assert(req.version == 1 && req.seq == seq && req.op == op &&
               req.worker == (op != STATUS) && req.epoch == (op != STATUS) &&
               !req.reserved[0] && !req.reserved[1] && !checksum(&req, sizeof req));
        arm_reply_t r = {.version=1, .seq=seq, .result=GRANTED,
            .epoch=1 + (seq >= 5), .active=seq >= 2 && seq <= 4, .retired=seq >= 5};
        if (seq >= 4) r.counters[0][1] = 16;
        if (mode == STALE && seq == 1) r.counters[0][0] = 1;
        if (mode == FLAT && seq == 3) r.counters[0][1] = 16;
        if (mode == REGRESS && seq == 2) r.counters[0][0] = 1;
        if (mode == FOREIGN && seq >= 4) r.counters[1][0] = 1;
        if (mode == UNSTABLE && seq == 6) r.counters[0][0] = 1;
        if (mode == SHORT && seq == 4) r.counters[0][1] = 15;
        if (seq >= 4 && mode != NO_SERVICE) {
            r.counters[2][1] = r.counters[0][1];
            r.counters[2][0] = mode == EXTRA_SERVICE ? 5 : seq == 4 ? 3 : 4;
        }
        r.check = checksum(&r, sizeof r);
        if (mode == INTERRUPT && seq == 3) assert(!clock_gettime(CLOCK_MONOTONIC, &begin));
        if (mode == INTERRUPT && seq == 4) {
            assert(!clock_gettime(CLOCK_MONOTONIC, &end));
            long long ns = (end.tv_sec - begin.tv_sec) * 1000000000LL + end.tv_nsec - begin.tv_nsec;
            fprintf(stderr, "interrupted STATUS spacing: %lld ns\n", ns);
            assert(ns >= 500000000LL);
        }
        assert(write(wire[0], &r, sizeof r) == sizeof r);
        if (mode == INTERRUPT && seq == 3) {
            struct timespec pause = {.tv_nsec = 100000000};
            assert(!nanosleep(&pause, NULL) && !kill(child, SIGUSR1));
        }
        if (mode == STALE) break;
    }
    int status;
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status));
    assert(WEXITSTATUS(status) == (mode == CLEAN || mode == INTERRUPT ? 0 : 1));
    char message[256] = {0};
    ssize_t bytes = read(errors[0], message, sizeof message);
    close(errors[0]);
    assert(bytes >= 0 && bytes < (ssize_t)sizeof message);
    static const char *const reasons[] = {NULL, "unexpected progress state", "(flat ",
        "(regression ", "(foreign ", "(unstable ", "(short before=0 after=3840)", NULL, "progress clock", "progress clock",
        "(service ", "(service "};
    if (mode == INTERRUPT) {
        uint64_t ns;
        assert(sscanf(message, "interval_ns=%" SCNu64, &ns) == 1 && ns >= 500000000);
    } else assert(mode == CLEAN ? !bytes : strstr(message, reasons[mode]) != NULL);
    if (mode == SHORT) assert(strstr(message, "interval_ns="));
    char receipt[256] = {0};
    ssize_t n = read(output[0], receipt, sizeof receipt);
    if (mode == CLEAN || mode == INTERRUPT) {
        assert(n > 0 && n < (ssize_t)sizeof receipt);
        assert(!strcmp(receipt, "{\"request\":\"" JOB_ID "\",\"before\":0,\"after\":4096,\"stopped\":[4096,0,4100,0],"
                                "\"seq\":6,\"epoch\":2,\"retired\":1}\n"));
        inspect_cases(claim, receipt);
    } else assert(n == 0 && lseek(claim, 0, SEEK_END) == 0);
    if (mode == SHORT) short_cases();
    else assert(access("short", F_OK) == -1 && errno == ENOENT);
    close(claim);
    assert(!unlink("claim"));
    close(wire[0]);
    close(output[0]);
}
static void replay_frames(void)
{
    unsigned accepted = 0, short_count = 0;
    arm_reply_t replies[6];
    size_t n;
    while ((n = fread(replies, 1, sizeof replies, stdin))) {
        assert(n == sizeof replies);
        const char *reason = progress_error(replies);
        if (reason) {
            assert(!strcmp(reason, "short"));
            ++short_count;
        } else ++accepted;
        erase_service(replies);
    }
    assert(feof(stdin) && !ferror(stdin) && short_count == 48 && accepted == 86);
    printf("PASS: service archive: %u short, %u at or over floor, %u altered refusals\n",
           short_count, accepted, short_count + accepted);
}

int main(int argc, char *argv[])
{
    if (argc == 2 && !strcmp(argv[1], "--frames")) {
        replay_frames();
        return 0;
    }
    assert(argc == 1);
    assert(!unsetenv("AOS_PROGRESS_TIMING"));
    exchanges();
    alarm(30);
    for (int mode = CLEAN; mode <= EXTRA_SERVICE; ++mode) job_exchange(mode);
    puts("PASS: missing and excessive service denials produce no receipt");
    alarm(0);
    puts("PASS: interrupted deadline preserved, clock error and early return stopped without receipt");
    puts("PASS: progress sequence, stale state, flat, regressing, foreign, unstable and short counts");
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
