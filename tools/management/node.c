// SPDX-License-Identifier: BSD-2-Clause
#define _POSIX_C_SOURCE 200809L
#ifdef AOS_USB_PROGRESS
#define _DEFAULT_SOURCE
#define AOS_USB_CONSOLE
#include "capture.h"
#include "usb_adapter.h"
#include <poll.h>
#endif
// A single request on the private ARM diagnostic port. Never retry an
// uncertain command or guess a sequence after a lost response.
#include <arm_port.h>
#include <err.h>
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/stat.h>
#include <unistd.h>
#include <time.h>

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


static arm_reply_t exchange(int fd, arm_request_t req)
{
#ifdef AOS_USB_PROGRESS
    struct pollfd line = { .fd = fd, .events = POLLIN };
    if (poll(&line, 1, 0) != 0) errx(1, "unexpected USB traffic, fence target");
#endif
    req.check = checksum(&req, sizeof req);
    if (write(fd, &req, sizeof req) != sizeof req) errx(1, "control write uncertain");
    arm_reply_t reply;
    for (size_t pos = 0; pos < sizeof reply;) {
        ssize_t n = read(fd, (char *)&reply + pos, sizeof reply - pos);
        if (n <= 0) errx(1, "incomplete response");
        pos += n;
    }
    if (!valid_reply(&req, &reply))
        errx(1, "invalid response, execution uncertain");
    return reply;
}

static uint64_t count(const arm_reply_t *reply, unsigned i)
{
    uint64_t n = 0;
    for (int j = 7; j >= 0; j--) n = (n << 8) | reply->counters[i][j];
    return n;
}

enum { REQUEST_LEN = 32 };
typedef struct {
    char id[REQUEST_LEN];
    arm_reply_t replies[6];
} progress_claim_t;
_Static_assert(sizeof(progress_claim_t) == REQUEST_LEN + 6 * sizeof(arm_reply_t), "claim layout");

static arm_request_t progress_request(unsigned i)
{
    arm_request_t request = {.version = PORT_VERSION, .seq = i + 1, .op = STATUS};
    if (i == 1 || i == 4) {
        request.op = i == 1 ? START : STOP;
        request.worker = FIRST;
        request.epoch = 1;
    }
    return request;
}

static int progress_state(unsigned i, const arm_reply_t *r)
{
    unsigned active = i >= 1 && i <= 3 ? FIRST : 0;
    unsigned done = i >= 4;
    return r->result == GRANTED && r->active == active &&
           r->epoch == 1 + done && r->retired == done &&
           (i || !memcmp(r->counters, (uint8_t[4][8]){{0}}, sizeof r->counters));
}

static const char *progress_error(const arm_reply_t *r)
{
    for (unsigned i = 0; i < 6; ++i) {
        arm_request_t req = progress_request(i);
        if (!valid_reply(&req, &r[i]) || !progress_state(i, &r[i])) return "state";
        if (!i) continue;
        if (count(&r[i], 1) || count(&r[i], 3)) return "foreign";
        if (count(&r[i], 0) < count(&r[i-1], 0) ||
            count(&r[i], 2) < count(&r[i-1], 2)) return "regression";
    }
    if (memcmp(r[4].counters, r[5].counters, sizeof r[4].counters)) return "unstable";
    if (count(&r[3], 0) <= count(&r[2], 0)) return "flat";
    // Single-vCPU admission.c has three setup denials and at most
    // one outstanding denial before the next worker publication.
    for (unsigned i = 1; i < 6; ++i) {
        uint64_t work = count(&r[i], 0), denied = count(&r[i], 2);
        if (denied < work || denied - work > 4 || (work && denied - work < 3))
            return "service";
    }
    if (count(&r[3], 0) < FLOOD_MIN) return "short";
    return NULL;
}

// Boot-local refusal evidence only. Never put this in the claim slot.
// A missing, partial or invalid record leaves the guard authoritative.
typedef struct {
    progress_claim_t job;
    uint8_t duration[sizeof(uint64_t)];
} short_record_t;
_Static_assert(sizeof(short_record_t) == sizeof(progress_claim_t) + 8, "short layout");

static void save_short(const char *path, const progress_claim_t *saved, uint64_t ns)
{
    short_record_t record = {.job = *saved};
    memcpy(record.duration, &ns, sizeof ns);
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_NONBLOCK, 0600);
    if (fd < 0) return;
    ssize_t n = write(fd, &record, sizeof record);
    if (close(fd) || n != sizeof record) warnx("short diagnostic incomplete");
}

static int read_short(const char *path, const char *id, progress_claim_t *job, uint64_t *ns)
{
    short_record_t record;
    struct stat st;
    int fd = open(path, O_RDONLY | O_NONBLOCK | O_NOFOLLOW);
    if (fd < 0) return 0;
    int valid = !fstat(fd, &st) && S_ISREG(st.st_mode) && st.st_size == sizeof record &&
                read(fd, &record, sizeof record) == sizeof record;
    if (close(fd) || !valid || memcmp(record.job.id, id, REQUEST_LEN)) return 0;
    const char *reason = progress_error(record.job.replies);
    if (!reason || strcmp(reason, "short")) return 0;
    memcpy(ns, record.duration, sizeof *ns);
    if (*ns < 500000000 || *ns >= UINT64_C(10000000000)) return 0;
    *job = record.job;
    return 1;
}

static void report_progress(const char *id, const arm_reply_t *r)
{
    printf("{\"request\":\"%s\",\"before\":%" PRIu64 ",\"after\":%" PRIu64
           ",\"stopped\":[%" PRIu64 ",0,%" PRIu64 ",0],\"seq\":6,\"epoch\":2,\"retired\":1}\n",
           id, count(&r[2], 0), count(&r[3], 0), count(&r[5], 0), count(&r[5], 2));
}

// The caller holds the manager control lock. Inspect only past evidence,
// without opening the control port, consuming a sequence or clearing a fault.
static int inspect_progress(const char *path, const char *id)
{
    int fd = open(path, O_RDONLY | O_NONBLOCK | O_NOFOLLOW);
    struct stat st;
    progress_claim_t saved;
    if (fd < 0 || fstat(fd, &st) || !S_ISREG(st.st_mode) || st.st_size != sizeof saved ||
        read(fd, &saved, sizeof saved) != sizeof saved || memcmp(saved.id, id, REQUEST_LEN) ||
        progress_error(saved.replies))
        errx(1, "Arm claim unconfirmed");
    close(fd);
    report_progress(id, saved.replies);
    return fflush(stdout) || ferror(stdout);
}

// One absolute deadline survives caught signals without restarting the
// interval. Keep the original alarm as the bound for the entire job.
static int progress_interval(uint64_t *ns)
{
    struct timespec start, end;
    if (clock_gettime(CLOCK_MONOTONIC, &start)) return errno;
    struct timespec deadline = start;
    deadline.tv_nsec += 500000000;
    if (deadline.tv_nsec >= 1000000000) {
        deadline.tv_sec++;
        deadline.tv_nsec -= 1000000000;
    }
    int rc;
    do {
        rc = clock_nanosleep(CLOCK_MONOTONIC, TIMER_ABSTIME, &deadline, NULL);
    } while (rc == EINTR);
    if (rc) return rc;
    if (clock_gettime(CLOCK_MONOTONIC, &end)) return errno;
    if (end.tv_sec < deadline.tv_sec ||
        (end.tv_sec == deadline.tv_sec && end.tv_nsec < deadline.tv_nsec)) return EIO;
    *ns = (uint64_t)(end.tv_sec - start.tv_sec) * UINT64_C(1000000000)
          + end.tv_nsec - start.tv_nsec;
    return 0;
}

// Never wait on the SSH reader while the worker is running.
static void progress(int fd, int claim, const char *id, const char *short_path)
{
    progress_claim_t saved;
    uint64_t interval_ns = 0;
    int clock_error = 0;
    memcpy(saved.id, id, REQUEST_LEN);
    for (unsigned i = 0; i < 6; ++i) {
        saved.replies[i] = exchange(fd, progress_request(i));
        if (!progress_state(i, &saved.replies[i]))
            errx(1, "unexpected progress state, fence target");
        // On clock failure finish the normal STOP and verification
        // sequence before refusing the claim. Never repeat an exchange.
        if (i == 2) clock_error = progress_interval(&interval_ns);
    }
    if (clock_error) errx(1, "progress clock failed, fence target (%d)", clock_error);
    const char *reason = progress_error(saved.replies);
    if (reason && !strcmp(reason, "short")) save_short(short_path, &saved, interval_ns);
    if (reason) errx(1, "invalid progress evidence, fence target (%s before=%" PRIu64
                     " after=%" PRIu64 ") interval_ns=%" PRIu64, reason, count(&saved.replies[2], 0),
                     count(&saved.replies[3], 0), interval_ns);
    if (write(claim, &saved, sizeof saved) != sizeof saved || close(claim))
        errx(1, "progress record uncertain");
    const char *timing = getenv("AOS_PROGRESS_TIMING");
    if (timing && !strcmp(timing, "1"))
        fprintf(stderr, "interval_ns=%" PRIu64 "\n", interval_ns);
    report_progress(id, saved.replies);
}

#ifdef AOS_USB_PROGRESS
// One trusted, isolated cable. Handshake markers are not authentication.
// Keep the same tty and collector lock until the entire job exits.
static int usb_handoff(const char *serial)
{
    int lock = open("/run/console.lock", O_RDWR | O_CREAT | O_NOFOLLOW, 0600);
    if (lock < 0 || flock(lock, LOCK_EX | LOCK_NB)) errx(1, "console busy");
    int fd = open_adapter("0", serial, O_RDWR);
    if (fcntl(fd, F_SETFL, 0)) err(1, "blocking UART");
    static const char matched[] = "\r\nAOS payload matched\r\n";
    static const char ready[] = "\r\nAOS-PORT-1\r\n";
    static const char refused[] = "AOS hash refused";
    char boot[16384];
    int seen = 0;
    alarm(30);
    fprintf(stderr, "WAITING FOR PRIMARY\n");
    for (size_t n = 1; n <= sizeof boot; n++) {
        if (read(fd, boot + n - 1, 1) != 1) errx(1, "USB boot interrupted");
#define ENDS(s) (n >= sizeof(s)-1 && !memcmp(boot+n-(sizeof(s)-1), s, sizeof(s)-1))
        if (ENDS(refused)) errx(1, "payload refused");
        if (ENDS(matched) && ++seen != 1) errx(1, "duplicate hash marker");
        if (ENDS(ready)) {
            if (!seen) errx(1, "missing hash marker");
            alarm(10);
            return fd;
        }
#undef ENDS
    }
    errx(1, "USB boot limit");
}
#endif

static int run_node(int argc, char **argv, const char *guard, const char *port,
                    const char *claim_path, const char *short_path)
{
    arm_request_t req = {.version = PORT_VERSION};
    int job = argc == 3 && !strcmp(argv[1], "progress");
    int inspect = argc == 3 && !strcmp(argv[1], "inspect");
    if (job || inspect) {
        if (strlen(argv[2]) != REQUEST_LEN || strspn(argv[2], "0123456789abcdef") != REQUEST_LEN)
            errx(2, "invalid Arm request ID");
    } else {
        if (argc == 3 && !strcmp(argv[2], "status")) {
            req.op = STATUS;
        } else if (argc == 5 && (!strcmp(argv[2], "start") || !strcmp(argv[2], "stop"))) {
            req.op = !strcmp(argv[2], "start") ? START : STOP;
            req.worker = number(argv[3]);
            req.epoch = number(argv[4]);
        } else errx(2, "aos-node progress|inspect REQUEST | SEQ status | SEQ start|stop WORKER EPOCH");
        req.seq = number(argv[1]);
    }
    alarm(job ? 10 : 4);
    int lock = open(guard, O_NOFOLLOW | O_NONBLOCK | (inspect ? O_RDONLY : O_CREAT | O_RDWR), 0600);
    if (inspect && lock < 0) errx(1, "Arm claim unconfirmed");
    if (lock < 0 || flock(lock, (inspect ? LOCK_SH : LOCK_EX) | LOCK_NB)) err(1, "operator busy");
    struct stat st;
    if (fstat(lock, &st) || !S_ISREG(st.st_mode)) errx(1, "invalid control lock");
    if (inspect && st.st_size == 1) {
        progress_claim_t failed;
        uint64_t ns;
        if (read_short(short_path, argv[2], &failed, &ns))
            errx(1, "previous exchange uncertain, fence target before recovery "
                 "(short before=%" PRIu64 " after=%" PRIu64 ") interval_ns=%" PRIu64,
                 count(&failed.replies[2], 0), count(&failed.replies[3], 0), ns);
    }
    if (st.st_size) errx(1, "previous exchange uncertain, fence target before recovery");
    if (inspect) return inspect_progress(claim_path, argv[2]);
#ifdef AOS_USB_PROGRESS
    if (!job) errx(2, "only USB progress allowed");
    if (!access(claim_path, F_OK) || errno != ENOENT)
        errx(1, "progress admission unavailable");
    int fd = usb_handoff(port);
#endif
    int claim = -1;
    if (job) {
        claim = open(claim_path, O_CREAT | O_EXCL | O_WRONLY, 0600);
        if (claim < 0) err(1, "progress admission unavailable");
    }
#ifndef AOS_USB_PROGRESS
    int fd = open(port, O_RDWR);
    if (fd < 0) err(1, "control");
#endif
    // While holding flock, arm before any byte can reach the target.
    // Alarm, kill, short I/O and failed validation leave the marker set.
    if (ftruncate(lock, 1)) err(1, "arm control lock");
    if (job) {
        progress(fd, claim, argv[2], short_path);
        if (fflush(stdout) || ferror(stdout)) err(1, "progress output uncertain");
        if (ftruncate(lock, 0)) err(1, "clear control lock");
        return 0;
    }
    arm_reply_t reply = exchange(fd, req);
    printf("{\"seq\":%u,\"result\":%u,\"active\":%u,\"epoch\":%u,\"retired\":%u,\"counters\":[",
           reply.seq, reply.result, reply.active, reply.epoch, reply.retired);
    for (unsigned i = 0; i < 4; i++) printf("%s%" PRIu64, i ? "," : "", count(&reply, i));
    int retired = req.op == START && reply.result == GRANTED && !reply.active;
    puts(retired ? "],\"retired_on_start\":true}" : "]}");
    if (fflush(stdout) || ferror(stdout)) errx(1, "control output uncertain");
    if (ftruncate(lock, 0)) err(1, "clear control lock");
    if (retired) return 4;
    return reply.result == GRANTED ? 0 : 3;
}

int main(int argc, char **argv)
{
#ifdef AOS_USB_PROGRESS
    if (argc == 3 && !strcmp(argv[1], "--inspect"))
        argv[1] = "inspect";
    else if (argc == 4 && !strcmp(argv[1], "--start") && usb_serial_valid(argv[3]))
        argv[1] = "progress";
    else errx(2, "aos-usb-progress --start REQUEST SERIAL | --inspect REQUEST");
    return run_node(3, argv, "/run/usb-job.lock", argc == 4 ? argv[3] : NULL,
                    "/run/usb-job.claim", "/run/usb-job.short");
#else
    return run_node(argc, argv, "/run/node.lock", "/dev/aos-control", "/run/progress.claim",
                    "/run/progress.short");
#endif
}
