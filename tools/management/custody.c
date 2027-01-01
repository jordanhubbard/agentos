// SPDX-License-Identifier: BSD-2-Clause
// Private disposable fence lab. One serving lifetime per resource.
// Replacements are permanently inhibited. No VM restoration or snapshots.
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <fcntl.h>
#include <linux/fs.h>
#include <openssl/ssl.h>
#include <poll.h>
#include <signal.h>
#include <sys/file.h>
#include <sys/syscall.h>
#include <sys/ioctl.h>
#include <sys/random.h>
#include <sys/un.h>
#include <time.h>
#include "fence_txn.h"

enum { COUNT = 8192, SECTOR = 512, QUERY = 1, UPDATE = 2 };
static const char *id;
static const char *roles[] = {"alpha", "beta", "storage", "network"};
static unsigned role, port, active, next, refused[2], invalid;
static int disk = -1;
static int live_io, recovery;
static char record[SECTOR];
static const struct sockaddr_un control = {.sun_family = AF_UNIX, .sun_path = "/run/custody"};

struct channel {
    SSL_CTX *ctx;
    X509 *pin;
};
static struct channel channels[2];

// The run provisions a distinct, self-signed data identity per participant.
// No TLS trust roots or private keys from the quorum are shared with data RPC.
static void setup(unsigned lane, int wrong)
{
    unsigned peer = role < 2 ? lane + 2 : lane;
    char path[64];
    snprintf(path, sizeof path, "/etc/%s.data.crt", roles[peer]);
    FILE *cert = fopen(path, "r");
    SSL_CTX *ctx = SSL_CTX_new(TLS_method());
    if (!cert || !ctx || !(channels[lane].pin = PEM_read_X509(cert, NULL, NULL, NULL)) ||
        !SSL_CTX_set_min_proto_version(ctx, TLS1_3_VERSION) ||
        SSL_CTX_load_verify_locations(ctx, path, NULL) != 1 ||
        SSL_CTX_use_certificate_file(ctx, wrong ? "/etc/other.crt" : "/etc/data.crt",
                                     SSL_FILETYPE_PEM) != 1 ||
        SSL_CTX_use_PrivateKey_file(ctx, wrong ? "/etc/other.key" : "/etc/data.key",
                                    SSL_FILETYPE_PEM) != 1 ||
        !SSL_CTX_check_private_key(ctx))
        errx(1, "data credentials");
    fclose(cert);
    SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER | SSL_VERIFY_FAIL_IF_NO_PEER_CERT, NULL);
    SSL_CTX_set_num_tickets(ctx, 0);
    channels[lane].ctx = ctx;
}

static SSL *session(int fd, unsigned lane)
{
    struct timeval limit = {.tv_sec = 2};
    if (setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &limit, sizeof limit) ||
        setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &limit, sizeof limit))
        err(1, "timeout");
    SSL *s = SSL_new(channels[lane].ctx);
    if (!s || SSL_set_fd(s, fd) != 1)
        errx(1, "TLS socket");
    if ((role < 2 ? SSL_connect(s) : SSL_accept(s)) == 1 && SSL_get_verify_result(s) == X509_V_OK &&
        SSL_get0_peer_certificate(s) && !X509_cmp(SSL_get0_peer_certificate(s), channels[lane].pin))
        return s;
    SSL_free(s);
    return NULL;
}

static int endpoint(unsigned subnet, int server)
{
    int fd = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_port = htons(8181)};
    char ip[32];
    if (subnet)
        snprintf(ip, sizeof ip, "10.73.%u.1", subnet);
    else
        strcpy(ip, "10.0.3.15");
    if (fd < 0 || !inet_aton(ip, &addr.sin_addr))
        err(1, "endpoint");
    if (server) {
        int reuse = 1;
        if (live_io && setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &reuse, sizeof reuse))
            err(1, "reuse");
        if (bind(fd, (void *)&addr, sizeof addr) || listen(fd, 8))
            err(1, "bind %s", ip);
    } else if (connect(fd, (void *)&addr, sizeof addr))
        err(1, "connect %s", ip);
    return fd;
}

// One fixed request per authenticated connection. The lane determines
// epoch. No request can select another disk, peer, offset range or listener.
static uint32_t call(unsigned, unsigned, uint32_t, int);
static unsigned effective_epoch(void);
#include "guest_io.h"

// Live lab only. eth0 is the management NIC. Count edges too, so a
// down/up between requests cannot reactivate the grant. Preserve active
// for conditional retirement even when all data access is inhibited.
static int carrier, losses, isolated;
static char baseline[32];
static uint64_t last_probe, last_quorum, last_peer;
static uint64_t max_quorum_age;
static int lost_quorum, settled;
enum { WATCH_MS = 2000 };

static uint64_t boot_ms(void)
{
    struct timespec ts;
    if (clock_gettime(CLOCK_BOOTTIME, &ts))
        err(1, "watch clock");
    return (uint64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static int expired(void)
{
    return last_probe && boot_ms() - last_probe >= WATCH_MS;
}

static int connected(void)
{
    char state[4], count[32];
    if (pread(carrier, state, sizeof state, 0) != 2 || memcmp(state, "1\n", 2))
        return 0;
    ssize_t n = pread(losses, count, sizeof count, 0);
    if (n < 2 || n >= (ssize_t)sizeof count || count[n - 1] != '\n')
        return 0;
    count[n - 1] = 0;
    if (strspn(count, "0123456789") != (size_t)n - 1)
        return 0;
    if (!baseline[0])
        memcpy(baseline, count, n);
    return !strcmp(count, baseline);
}

static int peer_fresh(void)
{
    return settled && last_peer && boot_ms() - last_peer < WATCH_MS;
}

static unsigned effective_epoch(void)
{
    if (!live_io || isolated)
        return isolated ? 0 : active;
    int online = connected();
    uint64_t age = last_quorum ? boot_ms() - last_quorum : 0;
    if (age > max_quorum_age)
        max_quorum_age = age;
    int stale = age >= WATCH_MS && !peer_fresh();
    if (!online || expired() || stale) {
        lost_quorum = online && stale && last_probe > last_quorum && !expired();
        isolated = 1;
        memset(record, 0, sizeof record);
        if (disk >= 0 && fdatasync(disk))
            err(1, "inhibit");
    }
    return isolated ? 0 : active;
}
static void serve(int listener, unsigned lane)
{
    int fd = accept4(listener, NULL, NULL, SOCK_CLOEXEC);
    if (fd < 0)
        err(1, "accept");
    SSL *s = session(fd, lane);
    uint32_t request[2], reply = UINT32_MAX;
    if (!s)
        ++invalid;
    else if (tls_data(s, request, sizeof request, 0)) {
        uint32_t op = ntohl(request[0]), seq = ntohl(request[1]);
        if (op >= BLOCK_READ) {
            guest_request(s, lane, op, seq);
            SSL_free(s);
            close(fd);
            return;
        }
        if (effective_epoch() != lane + 1) {
            if (op == UPDATE)
                ++refused[lane];
        } else if (op == QUERY) {
            reply = next;
        } else if (op == UPDATE && seq < COUNT && (disk >= 0 ? seq == next : seq >= next)) {
            memset(record, 0, sizeof record);
            snprintf(record, sizeof record, "aos %s %u %u\n", id, active, seq);
            if (disk >= 0 &&
                (pwrite(disk, record, SECTOR, seq * SECTOR) != SECTOR || fdatasync(disk)))
                err(1, "sync");
            reply = next = seq + 1;
        }
        reply = htonl(reply);
        (void)SSL_write(s, &reply, sizeof reply);
    }
    SSL_free(s);
    close(fd);
}

static uint32_t call(unsigned lane, unsigned op, uint32_t seq, int wrong)
{
    int fd = endpoint(1 + 2 * lane + role, 0);
    SSL *s = session(fd, lane);
    uint32_t request[] = {htonl(op), htonl(seq)}, reply = 0;
    int ok = s && SSL_write(s, request, sizeof request) == sizeof request &&
             SSL_read(s, &reply, sizeof reply) == sizeof reply;
    SSL_free(s);
    close(fd);
    if (ok == wrong)
        errx(1, "unexpected TLS outcome");
    return ntohl(reply);
}

static void writer(void)
{
    puts("start permitted");
    fflush(stdout);
    if (daemon(0, 0))
        err(1, "writer");
    if (guest_io) {
        bridge(2, "guest-block");
        bridge(3, "guest-http");
    }
    uint32_t seq = UINT32_MAX;
    for (int i = 0; i < 100 && seq == UINT32_MAX; ++i) {
        usleep(200000);
        seq = call(0, QUERY, 0, 0);
    }
    if (seq >= COUNT || (role == 0) != (seq == 0))
        errx(1, "wrong continuation");
    while (seq < COUNT) {
        uint32_t synced = call(0, UPDATE, seq, 0);
        // Keep submitting to both servers after a fence. Never advertise
        // an unsynced sector. The duplicate is deliberately stale.
        if (synced == UINT32_MAX) {
            if (seq && call(1, UPDATE, seq - 1, 0) == UINT32_MAX && live_io && !role &&
                call(1, QUERY, 0, 0) == UINT32_MAX)
                stale_io();
        } else {
            if (synced != seq + 1)
                errx(1, "wrong receipt");
            uint32_t published = call(1, UPDATE, seq, 0);
            if (published != synced && published != UINT32_MAX)
                errx(1, "wrong publication");
            seq = synced;
        }
        usleep(200000);
    }
}

// The event loop serializes control with all I/O. A seal clears the route
// or flushes the disk before publishing evidence. A failed compare or lost
// response cannot reopen the previous epoch.
static int transition(unsigned step)
{
    // Serialize cancellation with grants on this same loop. A late
    // grant requires version zero, so it cannot pass a cancellation.
    int retire = live_io && step == 5;
    int cancel = retire && !recovery && active == 0;
    int seal = step == 0;
    if (recovery && !retire)
        return 0;
    effective_epoch();
    if ((isolated || (live_io && (!last_probe || !last_quorum))) && !seal && !retire)
        return 0;
    unsigned epoch = retire ? 2 : (seal ? 1 : step);
    const char *key = roles[role];
    if (seal || retire) {
        if (!cancel && !recovery && active != epoch)
            return 0;
        settled = 0;
        last_peer = 0;
        active = 0;
        memset(record, 0, sizeof record);
        if (disk >= 0 && fdatasync(disk))
            err(1, "seal");
    } else if (step > 2 || active != 0)
        return 0;
    struct fence_txn tx;
    FILE *f = begin_txn(&tx);
    fprintf(f, "value(\"owner\") = \"%s-%u\"\nvalue(\"start/%u\") = \"%s-%u\"\n", id, epoch, epoch,
            id, epoch);
    if (live_io && epoch == 2)
        require_release(f, id, port);
    if (cancel) {
        fprintf(f,
                "version(\"grant/%s/2\") = \"0\"\nversion(\"validation/2\") = \"1\"\n"
                "value(\"validation/2\") = \"%s-2-%u-ready\"\n"
                "value(\"storage\") = \"%s-1-beta\"\nvalue(\"network\") = "
                "\"%s-1-beta-%u\"\n"
                "\nput grant/%s/2 %s-cancelled",
                key, id, port, id, id, port, key, id);
    } else if (retire) {
        if (recovery)
            fprintf(f, "version(\"start/2\") = \"1\"\nversion(\"validation/2\") = \"1\"\n");
        fprintf(f,
                "version(\"grant/%s/2\") = \"1\"\nvalue(\"grant/%s/2\") = \"%s\"\n"
                "value(\"validation/2\") = \"%s-2-%u-ready\"\n\nput grant/%s/2 "
                "%s-retired",
                key, key, id, id, port, key, id);
    } else if (seal) {
        fprintf(f, "value(\"intent/2\") = \"%s-2-%u\"\nversion(\"%s\") = \"0\"\n", id, port, key);
        fprintf(f, "\nput %s %s-1-beta", key, id);
        if (role == 3)
            fprintf(f, "-%u", port);
    } else {
        if (step == 1)
            fprintf(f, "version(\"%s\") = \"0\"\n", key);
        else
            fprintf(f,
                    "value(\"storage\") = \"%s-1-beta\"\nvalue(\"network\") = "
                    "\"%s-1-beta-%u\"\n",
                    id, id, port);
        if (live_io && step == 2)
            fprintf(f,
                    "version(\"validation/2\") = \"1\"\n"
                    "value(\"validation/2\") = \"%s-2-%u-ready\"\n",
                    id, port);
        fprintf(f, "version(\"grant/%s/%u\") = \"0\"\n\nput grant/%s/%u %s", key, epoch, key, epoch,
                id);
    }
    fputs("\n\nget owner\n\n", f);
    if (!finish_txn(&tx, f))
        return 0;
    active = retire ? 0 : step;
    return 1;
}

static int local(void)
{
    int fd = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0);
    if (fd < 0)
        err(1, "control");
    return fd;
}

// No I/O on the data service's event loop. Credit the beginning
// of each check so a delayed result cannot extend either window.
static void pulse(unsigned step, uint64_t start)
{
    unsigned char packet[sizeof step + sizeof start];
    memcpy(packet, &step, sizeof step);
    memcpy(packet + sizeof step, &start, sizeof start);
    int fd = local();
    char ok;
    if (connect(fd, (void *)&control, sizeof control) ||
        write(fd, packet, sizeof packet) != sizeof packet ||
        read(fd, &ok, 1) != 1 || ok != '+')
        errx(1, "watch expired");
    close(fd);
}

// Use an independent set of reverse forwards. A read proves recent
// quorum contact only. It cannot grant, rotate or retire authority.
static void quorum_watch(const char *instance)
{
    unsigned previous = 0;
    for (;;) {
        uint64_t start = boot_ms();
        int out[2];
        if (pipe(out))
            err(1, "watch pipe");
        pid_t child = fork();
        if (child < 0)
            err(1, "watch fork");
        if (!child) {
            if (dup2(out[1], 1) < 0)
                _exit(1);
            close(out[0]);
            close(out[1]);
            setenv("ETCDCTL_API", "3", 1);
            execl("/bin/etcdctl", "etcdctl", "--command-timeout=6s",
                  "--endpoints=https://127.0.0.1:2479,https://127.0.0.2:2480,https://127.0.0.3:2481",
                  "--insecure-transport=false", "--cacert=/etc/member.crt", "--cert=/etc/client.crt",
                  "--key=/etc/client.key", "get", "owner", "--consistency=l", (char *)NULL);
            _exit(1);
        }
        close(out[1]);
        FILE *reply = fdopen(out[0], "r");
        if (!reply)
            err(1, "watch output");
        char buf[64];
        int status;
        size_t n = fread(buf, 1, sizeof buf, reply);
        if (!feof(reply) || ferror(reply) || fclose(reply) ||
            waitpid(child, &status, 0) != child || status != 0)
            errx(1, "unconfirmed quorum read");
        // The owner is absent during initial provisioning only.
        if (n == 25 && !memcmp(buf, "owner\n", 6) && !memcmp(buf + 6, instance, 16) &&
            buf[22] == '-' && (buf[23] == '1' || buf[23] == '2') && buf[24] == '\n' &&
            (unsigned)(buf[23] - '0') >= previous)
            previous = buf[23] - '0';
        else if (n || previous)
            errx(1, "invalid quorum owner");
        pulse(11, start);
        usleep(500000);
    }
}

// One outstanding challenge on a dedicated SSH channel. Only the
// disposable VM's trusted root can reach the local control socket.
// Charge the round trip to the probe's start, never to its arrival.
static void watch(void)
{
    for (;;) {
        unsigned char challenge[16], reply[16];
        uint64_t start = boot_ms();
        if (getrandom(challenge, sizeof challenge, 0) != sizeof challenge ||
            write(1, challenge, sizeof challenge) != sizeof challenge)
            errx(1, "watch send");
        for (size_t got = 0; got < sizeof reply;) {
            ssize_t n = read(0, reply + got, sizeof reply - got);
            if (n <= 0)
                errx(1, "watch disconnected");
            got += (size_t)n;
        }
        if (memcmp(challenge, reply, sizeof reply))
            errx(1, "watch mismatch");
        pulse(7, start);
        usleep(250000);
    }
}

// A read-only check after election. Require a voter read begun after
// this command started, without refreshing either watch from the caller.
static void source_contact(void)
{
    uint64_t start = boot_ms();
    for (unsigned i = 0; i < 80; ++i) {
        unsigned step = 18;
        uint64_t state[4];
        int fd = local();
        if (connect(fd, (void *)&control, sizeof control) ||
            write(fd, &step, sizeof step) != sizeof step ||
            recv(fd, state, sizeof state, MSG_TRUNC) != sizeof state)
            errx(1, "contact status");
        close(fd);
        if (state[0] != 1 || state[1] > start) {
            printf("%llu %llu %llu\n", (unsigned long long)state[0],
                   (unsigned long long)state[2], (unsigned long long)state[3]);
            return;
        }
        usleep(50000);
    }
    errx(1, "no post-election read");
}

// Both ends of this stream are dedicated pinned SSH sessions. The host
// only splices bytes. No peer input is interpreted as a local command.
struct peer_reply {
    unsigned char nonce[16], instance[16], service[2], resource, confirmed;
};

static void receive_peer(void *data, size_t length)
{
    unsigned char *p = data;
    while (length) {
        ssize_t n = read(0, p, length);
        if (n <= 0)
            errx(1, "peer disconnected");
        p += n;
        length -= n;
    }
}

static void peer_watch(void)
{
    for (;;) {
        unsigned char nonce[16], challenge[16];
        struct peer_reply own, peer;
        uint64_t start = boot_ms();
        if (getrandom(nonce, sizeof nonce, 0) != sizeof nonce ||
            write(1, nonce, sizeof nonce) != sizeof nonce)
            errx(1, "peer challenge");
        receive_peer(challenge, sizeof challenge);
        unsigned step = 16;
        int fd = local();
        if (connect(fd, (void *)&control, sizeof control) ||
            write(fd, &step, sizeof step) != sizeof step ||
            recv(fd, &own, sizeof own, MSG_TRUNC) != sizeof own)
            errx(1, "local peer state");
        close(fd);
        memcpy(own.nonce, challenge, sizeof challenge);
        if (write(1, &own, sizeof own) != sizeof own)
            errx(1, "peer response");
        receive_peer(&peer, sizeof peer);
        if (memcmp(peer.nonce, nonce, sizeof nonce) ||
            memcmp(peer.instance, own.instance, sizeof peer.instance) ||
            memcmp(peer.service, own.service, sizeof peer.service) ||
            peer.resource != (own.resource == 2 ? 3 : 2) || peer.confirmed > 1)
            errx(1, "wrong peer");
        if (own.confirmed && peer.confirmed)
            pulse(15, start);
        usleep(250000);
    }
}

// Empty /run also occurs after a management reboot. Check the surviving
// quorum under this resource's own identity before creating a new file.
// These comparisons never update a grant or authorize data traffic.
enum history_action { CHECK_HISTORY, PREPARE_PAIR, CONFIRM_PAIR };
static int history_matches(int granted, int retired, enum history_action action)
{
    struct fence_txn tx;
    FILE *f = begin_txn(&tx);
    const char *key = roles[role];
    char expected[64] = "SUCCESS\n\n";
    if (granted) {
        require_release(f, id, port);
        fprintf(f, "value(\"owner\") = \"%s-2\"\nversion(\"start/2\") = \"1\"\n"
                   "value(\"start/2\") = \"%s-2\"\nversion(\"validation/2\") = \"1\"\n"
                   "value(\"validation/2\") = \"%s-2-%u-ready\"\n"
                   "value(\"grant/%s/1\") = \"%s\"\nversion(\"grant/%s/2\") = \"%u\"\n"
                   "value(\"grant/%s/2\") = \"%s%s\"\n",
                id, id, id, port, key, id, key, retired ? 2u : 1u, key, id,
                retired ? "-retired" : "");
        snprintf(expected, sizeof expected, "SUCCESS\n\nowner\n%s-2\n", id);
        if (action != CHECK_HISTORY) {
            const char *peer = roles[role == 2 ? 3 : 2];
            fprintf(f, "version(\"grant/%s/2\") = \"1\"\nvalue(\"grant/%s/2\") = \"%s\"\n",
                    peer, peer, id);
            if (action == PREPARE_PAIR) {
                fprintf(f, "version(\"settle/%s/2\") = \"0\"\n\nput settle/%s/2 %s-2-%u\n\n"
                           "get owner\n\n", key, key, id, port);
                return finish_txn(&tx, f);
            }
            for (unsigned i = 2; i <= 3; ++i)
                fprintf(f, "version(\"settle/%s/2\") = \"1\"\n"
                           "value(\"settle/%s/2\") = \"%s-2-%u\"\n",
                        roles[i], roles[i], id, port);
        }
    } else {
        fprintf(f, "version(\"owner\") = \"0\"\nversion(\"grant/%s/1\") = \"0\"\n"
                   "version(\"grant/%s/2\") = \"0\"\n", key, key);
    }
    fputs("\nget owner\n\nget owner\n\n", f);
    return finish_txn_expect(&tx, f, expected);
}

// Leave the identity in this VM's /run across daemon death. A stale
// pathname alone cannot fence a running owner. Hold the lock for life.
static void claim(void)
{
    const char *path = "/run/custody.identity";
    char expected[64], saved[64];
    int len = snprintf(expected, sizeof expected, "%s %s %u\n", roles[role], id, port);
    int fd = open(path, O_CLOEXEC | O_NOFOLLOW | O_RDONLY);
    int create = fd < 0 && errno == ENOENT;
    if (create) {
        if (!history_matches(recovery, 0, CHECK_HISTORY) &&
            !(recovery && history_matches(1, 1, CHECK_HISTORY)))
            errx(1, "%s", recovery ? "wrong custody identity" : "custody unavailable");
        fd = open(path, O_CLOEXEC | O_NOFOLLOW | O_CREAT | O_EXCL | O_WRONLY, 0600);
    } else if (!recovery) {
        errx(1, "custody unavailable");
    }
    if (fd < 0 || flock(fd, LOCK_EX | LOCK_NB))
        errx(1, "custody unavailable");
    if (create) {
        if (write(fd, expected, len) != len || fsync(fd))
            err(1, "custody identity");
        if (!recovery)
            return;
    } else if (read(fd, saved, sizeof saved) != len || memcmp(saved, expected, len))
        errx(1, "wrong custody identity");
    isolated = 1;
    if (unlink(control.sun_path) && errno != ENOENT)
        err(1, "stale socket");
}

// Fault injection through the private management VM only. Observe exit
// on a pidfd opened before allowing the server to kill itself.
static void crash_server(void)
{
    int fd = local();
    unsigned step = 10;
    pid_t pid;
    if (connect(fd, (void *)&control, sizeof control) ||
        write(fd, &step, sizeof step) != sizeof step ||
        read(fd, &pid, sizeof pid) != sizeof pid || pid <= 1)
        errx(1, "missing daemon");
    struct pollfd p = {syscall(SYS_pidfd_open, pid, 0), POLLIN, 0};
    if (p.fd < 0 || write(fd, "!", 1) != 1 || poll(&p, 1, 3000) != 1 || !(p.revents & POLLIN))
        errx(1, "daemon exit unconfirmed");
    puts("daemon exited");
}

static void server(void)
{
    if (live_io) {
        claim();
        carrier = open("/sys/class/net/eth0/carrier", O_RDONLY | O_CLOEXEC);
        losses = open("/sys/class/net/eth0/carrier_down_count", O_RDONLY | O_CLOEXEC);
        if (!connected())
            errx(1, "management carrier unavailable");
    }
    if (role == 2) {
        char serial[32];
        FILE *file = fopen("/sys/block/vda/serial", "r");
        if (!file || fscanf(file, "%31s", serial) != 1 || strcmp(serial, id))
            errx(1, "disk serial");
        fclose(file);
        disk = open("/dev/vda", O_RDWR | O_CLOEXEC | O_DSYNC | O_EXCL);
        uint64_t size;
        if (disk < 0 || ioctl(disk, BLKGETSIZE64, &size) ||
            size != (COUNT + (guest_io ? GUEST_SECTORS : 0)) * SECTOR)
            err(1, "disk");
        static char contents[COUNT * SECTOR];
        if (pread(disk, contents, sizeof contents, 0) != sizeof contents)
            err(1, "scan");
        for (size_t i = 0; !recovery && i < sizeof contents; ++i)
            if (contents[i])
                errx(1, "nonempty disk");
    }
    unsigned first = 1 + 2 * (role - 2);
    struct pollfd p[] = {{local(), POLLIN, 0},
                         {endpoint(first, 1), POLLIN, 0},
                         {endpoint(first + 1, 1), POLLIN, 0},
                         {role == 3 ? endpoint(0, 1) : -1, POLLIN, 0}};
    if (bind(p[0].fd, (void *)&control, sizeof control) || listen(p[0].fd, 4))
        err(1, "control");
    if (daemon(0, 0))
        err(1, "daemon");
    for (;;) {
        if (poll(p, 4, -1) < 0)
            err(1, "poll");
        if (p[0].revents & POLLIN) {
            int fd = accept4(p[0].fd, NULL, NULL, SOCK_CLOEXEC);
            unsigned step;
            unsigned char packet[sizeof step + sizeof(uint64_t)];
            ssize_t len = recv(fd, packet, sizeof packet, MSG_TRUNC);
            if (len != sizeof step && len != sizeof packet)
                err(1, "command");
            memcpy(&step, packet, sizeof step);
            if ((step == 7 || step == 11 || step == 15) && live_io) {
                uint64_t start;
                if (len == sizeof packet) {
                    memcpy(&start, packet + sizeof step, sizeof start);
                    effective_epoch();
                    uint64_t now = boot_ms();
                    uint64_t *last = step == 7 ? &last_probe : step == 15 ? &last_peer : &last_quorum;
                    if (!isolated && start > *last && now - start < WATCH_MS &&
                        (step == 15 ? settled && active == 2 : !*last || now - *last < WATCH_MS)) {
                        *last = start;
                        if (write(fd, "+", 1) != 1)
                            err(1, "watch acknowledgement");
                    }
                }
            } else if (len != sizeof step) {
                dprintf(fd, "refused\n");
            } else if (step == 18 && live_io) {
                unsigned epoch = effective_epoch();
                uint64_t state[] = {epoch, last_quorum, max_quorum_age, lost_quorum};
                if (write(fd, state, sizeof state) != sizeof state)
                    err(1, "contact status");
            } else if (step == 16 && live_io) {
                struct peer_reply state = {.resource = role, .service = {port >> 8, port},
                                           .confirmed = effective_epoch() == 2 && settled};
                memcpy(state.instance, id, sizeof state.instance);
                if (write(fd, &state, sizeof state) != sizeof state)
                    err(1, "peer state");
            } else if (step == 17 && live_io) {
                dprintf(fd, "%s\n", effective_epoch() == 2 && peer_fresh() ? "paired" : "refused");
            } else if (step == 10 && live_io && (active == 2 || recovery)) {
                pid_t pid = getpid();
                char ack;
                struct pollfd ready = {fd, POLLIN, 0};
                if (write(fd, &pid, sizeof pid) == sizeof pid && poll(&ready, 1, 2000) == 1 &&
                    read(fd, &ack, 1) == 1 && ack == '!')
                    raise(SIGKILL);
            } else if (step == 8 && live_io) {
                effective_epoch();
                dprintf(fd, "%s\n", last_probe && last_quorum && !isolated ? "watching" : "refused");
            } else if ((step == 13 || step == 14) && live_io) {
                // The trusted controller requests this only after guest
                // replay. Keep the SSH and carrier checks for the life of
                // the established owner, even after all voters exit.
                if (!recovery && !settled && effective_epoch() == 2 &&
                    accepted[1] && history_matches(1, 0, step == 14 ? PREPARE_PAIR : CONFIRM_PAIR)
                    && effective_epoch() == 2) {
                    settled = step == 13;
                    dprintf(fd, "%s\n", settled ? "settled" : "prepared");
                } else {
                    dprintf(fd, "refused\n");
                }
            } else if (step == 12 && live_io) {
                effective_epoch();
                dprintf(fd, "%s\n", lost_quorum && active == 2 && connected()
                        ? "quorum-expired-echo-fresh" : "refused");
            } else if (step == 9 && live_io) {
                effective_epoch();
                dprintf(fd, "%s\n", isolated && active == 2 && connected() && expired()
                        ? "expired-carrier-up" : "refused");
            } else if (step == 4 && guest_io)
                dprintf(fd, "%u %u %u %u %u %u\n", accepted[0], accepted[1], blocked[0], blocked[1],
                        blocked_writes[0], blocked_writes[1]);
            else if (step == 3)
                dprintf(fd, "%u %u %u %u %u\n", effective_epoch(), next, refused[0], refused[1],
                        invalid);
            else if (step == 6 && live_io)
                dprintf(fd, "%s\n",
                        !effective_epoch() && isolated && active == 2 ? "isolated-2" : "refused");
            else
                dprintf(fd, "%s\n", transition(step) ? "applied" : "refused");
            close(fd);
        }
        for (int i = 1; i <= 2; ++i)
            if (p[i].revents & POLLIN)
                serve(p[i].fd, i - 1);
        if (p[3].revents & POLLIN) {
            int fd = accept4(p[3].fd, NULL, NULL, SOCK_NONBLOCK);
            if (fd < 0)
                err(1, "public accept");
            if (effective_epoch() && record[0])
                (void)send(fd, record, strlen(record), MSG_NOSIGNAL);
            close(fd);
        }
    }
}

// One preconnected SSH client per service. Only the server can issue
// a withdrawal proof or consume an epoch grant. Losing stdin leaves
// the resource at its last committed step.
static int request_step(unsigned op)
{
    int fd = local();
    char buf[64];
    if (connect(fd, (void *)&control, sizeof control) || write(fd, &op, sizeof op) != sizeof op)
        err(1, "control");
    ssize_t n = read(fd, buf, sizeof buf);
    close(fd);
    if (n == 8 && !memcmp(buf, "applied\n", 8))
        return 1;
    if (n == 8 && !memcmp(buf, "refused\n", 8))
        return 0;
    errx(1, "invalid step response %u", op);
}
static void await_step(const char *message, char token)
{
    char c;
    puts(message);
    fflush(stdout);
    if (read(0, &c, 1) != 1 || c != token)
        errx(1, "abandoned step");
}
static void cutover(int omit_reply)
{
    await_step("prepared", '-');
    unsigned query = 3, epoch, frozen;
    char state[128] = {0};
    if (!request_step(0))
        errx(1, "seal refused");
    int fd = local();
    if (connect(fd, (void *)&control, sizeof control) ||
        write(fd, &query, sizeof query) != sizeof query || read(fd, state, sizeof state - 1) <= 0 ||
        sscanf(state, "%u %u", &epoch, &frozen) != 2 || epoch || !frozen)
        errx(1, "seal status");
    close(fd);
    fprintf(stderr, "sealed-next %u\n", frozen);
    if (request_step(0) || request_step(1) || request_step(2))
        errx(1, "unexpected pre-grant transition");
    await_step("sealed", '+');
    int granted = request_step(2);
    /* Lab fault at the SSH client boundary. The service has already
     * completed its ordinary transaction. Never hide a refusal. */
    if (granted && omit_reply)
        return;
    puts(granted ? "granted" : "grant refused");
}

int main(int argc, char **argv)
{
    signal(SIGPIPE, SIG_IGN);
    guest_io = access("/etc/guest-io", F_OK) == 0;
    live_io = access("/etc/live-io", F_OK) == 0;
    if (live_io && argc == 2 && !strcmp(argv[1], "crash")) {
        crash_server();
        return 0;
    }
    if (live_io && argc == 2 && !strcmp(argv[1], "watch"))
        watch();
    if (live_io && argc == 2 && !strcmp(argv[1], "peer-watch"))
        peer_watch();
    if (live_io && argc == 2 && !strcmp(argv[1], "source-contact")) {
        source_contact();
        return 0;
    }
    if (live_io && argc == 3 && !strcmp(argv[1], "quorum-watch") &&
        strlen(argv[2]) == 16 && strspn(argv[2], "0123456789abcdef") == 16)
        quorum_watch(argv[2]);
    int omit_reply = argc == 2 && !strcmp(argv[1], "cutover-no-reply");
    if (live_io && argc == 2 && (!strcmp(argv[1], "cutover") || omit_reply)) {
        cutover(omit_reply);
        return 0;
    }
    int wait = argc == 2 && !strcmp(argv[1], "wait-grant");
    int diagnosis = live_io && argc == 2 && !strcmp(argv[1], "quorum-status");
    int settle = live_io && argc == 2 && !strcmp(argv[1], "settle");
    int prepare = live_io && argc == 2 && !strcmp(argv[1], "prepare-settlement");
    int paired = live_io && argc == 2 && !strcmp(argv[1], "wait-pair");
    if (wait || diagnosis || settle || prepare || paired || (argc == 2 && strlen(argv[1]) == 1 &&
                 strchr(live_io ? "012345689" : (guest_io ? "01234" : "0123"), argv[1][0]))) {
        unsigned step = wait ? 2u : diagnosis ? 12u : settle ? 13u : prepare ? 14u : paired ? 17u :
                        (unsigned)(argv[1][0] - '0');
        for (unsigned i = 0; i < 80; ++i) {
            int fd = local();
            char buf[128];
            if (connect(fd, (void *)&control, sizeof control) ||
                write(fd, &step, sizeof step) != sizeof step)
                err(1, "command");
            ssize_t n = read(fd, buf, sizeof buf);
            close(fd);
            if ((step == 8 || paired) && n == 8 && !memcmp(buf, "refused\n", 8)) {
                usleep(50000);
                continue;
            }
            if (wait && n == 8 && !memcmp(buf, "refused\n", 8)) {
                if (!i) {
                    puts("grant pending");
                    fflush(stdout);
                }
                usleep(250000);
                continue;
            }
            if (n <= 0 || write(1, buf, n) != n)
                err(1, "response");
            return 0;
        }
        errx(1, "grant deadline");
    }
    if (argc != 4 || strlen(argv[2]) != 16 || strspn(argv[2], "0123456789abcdef") != 16)
        return 1;
    id = argv[2];
    int wrong = !strcmp(argv[1], "wrong");
    recovery = live_io && (!strcmp(argv[1], "recover-storage") || !strcmp(argv[1], "recover-network"));
    if (recovery || !strcmp(argv[1], "storage") || !strcmp(argv[1], "network")) {
        role = !strcmp(argv[1] + (recovery ? 8 : 0), "storage") ? 2 : 3;
        port = strtoul(argv[3], NULL, 10);
        if (port < 1024 || port > 65535)
            return 1;
    } else {
        if (strcmp(argv[3], "1") && strcmp(argv[3], "2"))
            return 1;
        role = argv[3][0] - '1';
    }
    setup(0, wrong);
    setup(1, wrong);
    if (role >= 2)
        server();
    else if (!strcmp(argv[1], "writer"))
        writer();
    else if (live_io && !strcmp(argv[1], "probe-denied")) {
        unsigned char data[SECTOR];
        for (unsigned i = 0; i < 2; ++i)
            if (call(i, QUERY, 0, 0) != UINT32_MAX)
                return 1;
        stale_io();
        if (request_data(FETCH, 0, data))
            return 1;
        puts("queries write read frame fetch refused");
    } else if (wrong || !strcmp(argv[1], "denied")) {
        for (unsigned i = 0; i < 2; ++i)
            if (call(i, UPDATE, 0, wrong) != UINT32_MAX && !wrong)
                return 1;
        puts(wrong ? "wrong certificate refused" : "inactive refused");
    } else
        return 1;
    return 0;
}
