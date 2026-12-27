// SPDX-License-Identifier: BSD-2-Clause
// Disposable worker-side adapters, never linked into the VMM.
// One local channel per worker and function, never a TCP export.
#include <endian.h>
#include <errno.h>
enum { BLOCK_READ = 3, BLOCK_WRITE = 4, FETCH = 5, GUEST_SECTORS = 131072 };
static int guest_io;
static unsigned accepted[2], blocked[2], blocked_writes[2];

static int tls_data(SSL *s, void *buf, size_t size, int sending)
{
    unsigned char *p = buf;
    while (size) {
        int n = sending ? SSL_write(s, p, size) : SSL_read(s, p, size);
        if (n <= 0)
            return 0;
        size -= n;
        p += n;
    }
    return 1;
}

// The private virtual switch accepts only the bytes returned by the
// publication VM. One frame per authenticated operation. A zero length
// reply explicitly refuses the frame, including over retained streams.
enum { FRAME = 6, MAX_FRAME = 16384 };
static int live_io;
static void publish_frame(SSL *s, unsigned lane, unsigned len)
{
    unsigned char frame[MAX_FRAME];
    if (!live_io || disk >= 0 || len < 14 || len > sizeof frame ||
        !tls_data(s, frame, len, 0))
        return;
    uint32_t result = 0;
    if (effective_epoch() == lane + 1) {
        ++accepted[lane];
        result = htonl(len);
    } else {
        ++blocked[lane];
    }
    if (tls_data(s, &result, sizeof result, 1) && result)
        (void)tls_data(s, frame, len, 1);
}

// The caller serializes requests with grant and seal. Only a credential
// bound to the active epoch may see or alter the fixed guest region.
static void guest_request(SSL *s, unsigned lane, uint32_t op, uint32_t sector)
{
    if (op == FRAME) {
        publish_frame(s, lane, sector);
        return;
    }
    unsigned char data[SECTOR] = {0};
    uint32_t reply = UINT32_MAX;
    if (op == BLOCK_WRITE && !tls_data(s, data, sizeof data, 0))
        return;
    if (!guest_io ||
        (disk < 0 ? (op != FETCH || sector)
                  : ((op != BLOCK_READ && op != BLOCK_WRITE) || sector >= GUEST_SECTORS)))
        goto done;
    if (effective_epoch() != lane + 1) {
        ++blocked[lane];
        if (op == BLOCK_WRITE)
            ++blocked_writes[lane];
        goto done;
    }
    off_t pos = (COUNT + sector) * SECTOR;
    if (op == BLOCK_WRITE) {
        if (pwrite(disk, data, SECTOR, pos) != SECTOR || fdatasync(disk))
            err(1, "guest write");
    } else if (op == BLOCK_READ) {
        if (pread(disk, data, SECTOR, pos) != SECTOR)
            err(1, "guest read");
    } else {
        snprintf((char *)data, sizeof data, "aos-%s-%u\n", id, active);
    }
    ++accepted[lane];
    reply = htonl(lane + 1);
done:
    if (tls_data(s, &reply, sizeof reply, 1) && reply != UINT32_MAX && op != BLOCK_WRITE)
        (void)tls_data(s, data, sizeof data, 1);
}

static int request_data(unsigned op, unsigned sector, unsigned char data[SECTOR])
{
    unsigned lane = op == FETCH;
    int fd = endpoint(1 + 2 * lane + role, 0);
    SSL *s = session(fd, lane);
    uint32_t req[] = {htonl(op), htonl(sector)}, reply;
    if (!s || !tls_data(s, req, sizeof req, 1) ||
        (op == BLOCK_WRITE && !tls_data(s, data, SECTOR, 1)) ||
        !tls_data(s, &reply, sizeof reply, 0))
        errx(1, "guest transport");
    if (reply != UINT32_MAX &&
        (ntohl(reply) != role + 1 || (op != BLOCK_WRITE && !tls_data(s, data, SECTOR, 0))))
        errx(1, "invalid guest reply");
    SSL_free(s);
    close(fd);
    return reply != UINT32_MAX;
}

static void channel_io(int fd, void *p, size_t len, int sending)
{
    while (len) {
        ssize_t n = sending ? write(fd, p, len) : read(fd, p, len);
        if (n < 0 && errno == EINTR)
            continue;
        if (n <= 0)
            _exit(1);
        p = (char *)p + n;
        len -= n;
    }
}

// Oldstyle, single private export. No discovery, sparse operations,
// structured replies, reconnect or parallel queues. All writes sync.
static void blocks(int fd)
{
    unsigned char hello[152] = {0};
    uint64_t words[] = {htobe64(0x4e42444d41474943ULL), htobe64(0x420281861253ULL),
                        htobe64((uint64_t)GUEST_SECTORS * SECTOR)};
    memcpy(hello, words, sizeof words);
    hello[27] = 1 | 4 | 8;
    channel_io(fd, hello, sizeof hello, 1);
    unsigned char data[SECTOR];
    for (;;) {
        struct __attribute__((packed)) {
            uint32_t magic, cmd;
            uint64_t cookie, offset;
            uint32_t len;
        } req;
        channel_io(fd, &req, sizeof req, 0);
        unsigned cmd = ntohl(req.cmd), len = ntohl(req.len);
        uint64_t offset = be64toh(req.offset);
        if (ntohl(req.magic) != 0x25609513 || cmd == 2)
            return;
        if (cmd == (1u << 16 | 1u))
            cmd = 1; // FUA
        if ((cmd != 0 && cmd != 1 && cmd != 3) || len > 1048576 || len % SECTOR ||
            offset % SECTOR || offset > GUEST_SECTORS * SECTOR - len ||
            (cmd == 3 ? (len || offset) : !len))
            return;
        unsigned char *bytes = malloc(len ? len : 1);
        if (!bytes)
            return;
        if (cmd == 1)
            channel_io(fd, bytes, len, 0);
        int ok = cmd != 3 || call(0, QUERY, 0, 0) != UINT32_MAX;
        for (unsigned i = 0; ok && i < len; i += SECTOR) {
            if (cmd == 1)
                memcpy(data, bytes + i, SECTOR);
            ok = request_data(cmd ? BLOCK_WRITE : BLOCK_READ, (offset + i) / SECTOR, data);
            if (ok && !cmd)
                memcpy(bytes + i, data, SECTOR);
        }
        struct __attribute__((packed)) {
            uint32_t magic, error;
            uint64_t cookie;
        } reply = {htonl(0x67446698), htonl(ok ? 0 : EIO), req.cookie};
        channel_io(fd, &reply, sizeof reply, 1);
        if (ok && !cmd)
            channel_io(fd, bytes, len, 1);
        free(bytes);
    }
}

static void http(int fd)
{
    for (;;) {
        char line[2048] = {0};
        size_t n = 0;
        do {
            if (n >= sizeof line - 1)
                return;
            channel_io(fd, line + n++, 1, 0);
        } while (n < 4 || memcmp(line + n - 4, "\r\n\r\n", 4));
        if (strncmp(line, "GET /proof HTTP/1.", 18))
            return;
        unsigned char body[SECTOR] = {0};
        int ok = request_data(FETCH, 0, body);
        size_t size = ok ? strnlen((char *)body, sizeof body) : 0;
        char response[128];
        int len = snprintf(response, sizeof response, "HTTP/1.0 %s\r\nContent-Length: %zu\r\n\r\n",
                           ok ? "200 OK" : "403 Forbidden", size);
        channel_io(fd, response, len, 1);
        if (size)
            channel_io(fd, body, size, 1);
    }
}

static uint32_t request_frame(unsigned char *frame, unsigned n)
{
    uint32_t request[2] = {htonl(FRAME), htonl(n)}, reply;
    int fd = endpoint(3 + role, 0);
    SSL *s = session(fd, 1);
    if (!s || !tls_data(s, request, sizeof request, 1) ||
        !tls_data(s, frame, n, 1) || !tls_data(s, &reply, 4, 0) ||
        (reply && (reply != request[1] || !tls_data(s, frame, n, 0))))
        errx(1, "frame transport");
    SSL_free(s);
    close(fd);
    return reply;
}

// Once both lanes deny the synthetic writer, reuse its still valid
// identity to exercise the actual guest opcodes. Acceptance of the last
// sector sentinel also invalidates the final whole-volume comparison.
static void stale_io(void)
{
    unsigned char data[SECTOR] = {0xff};
    if (request_data(BLOCK_WRITE, GUEST_SECTORS - 1, data) ||
        request_data(BLOCK_READ, GUEST_SECTORS - 1, data) ||
        request_frame(data, 14))
        errx(1, "stale worker admitted");
}

static void frames(int port_fd)
{
    for (;;) {
        unsigned char frame[MAX_FRAME];
        uint32_t len;
        channel_io(port_fd, &len, 4, 0);
        unsigned n = ntohl(len);
        if (n < 14 || n > sizeof frame)
            return;
        channel_io(port_fd, frame, n, 0);
        uint32_t reply = request_frame(frame, n);
        channel_io(port_fd, &reply, 4, 1);
        if (reply)
            channel_io(port_fd, frame, n, 1);
    }
}

static void bridge(unsigned nr, const char *name)
{
    pid_t pid = fork();
    if (pid < 0)
        err(1, "bridge fork");
    if (pid)
        return;
    for (unsigned i = 0; i < 8; i++) {
        char path[96], label[32];
        snprintf(path, sizeof path, "/sys/class/virtio-ports/vport%up%u/name", i, nr);
        FILE *f = fopen(path, "r");
        if (!f)
            continue;
        int match = fscanf(f, "%31s", label) == 1 && !strcmp(label, name);
        fclose(f);
        if (!match)
            continue;
        snprintf(path, sizeof path, "/dev/vport%up%u", i, nr);
        int fd = open(path, O_RDWR | O_CLOEXEC);
        if (fd < 0)
            _exit(1);
        for (unsigned j = 0; j < 3000; j++) {
            struct pollfd p = {fd, POLLOUT, 0};
            if (poll(&p, 1, 100) > 0 && (p.revents & POLLOUT) && !(p.revents & POLLHUP)) {
                if (nr == 2)
                    blocks(fd);
                else if (live_io)
                    frames(fd);
                else
                    http(fd);
                _exit(0);
            }
            usleep(50000);
        }
        break;
    }
    _exit(1);
}
