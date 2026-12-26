// SPDX-License-Identifier: BSD-2-Clause
// Trusted Linux compute lab. Each connection belongs to one worker.
// No executable, path, command or shader code is accepted over the network.
#define _GNU_SOURCE
#include "checkpoint.h"
#include "pool.h"
#include "queue.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <netinet/tcp.h>
#include <openssl/err.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>

_Static_assert(__BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__,
               "v1 uses little-endian words");
#define CHECK(x)                                                               \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "pool stopped at %s\n", #x);                             \
      exit(2);                                                                 \
    }                                                                          \
  } while (0)
enum { WIRE_VERSION = 1, DEADLINE = 30000, HELLO_MS = 3000 };
struct hello {
  uint32_t version, mode, slot;
  unsigned char binary[32], program[32], boot[36];
};
_Static_assert(sizeof(struct hello) == 112, "hello layout");
struct peer {
  SSL *tls;
  unsigned char boot[36];
  int64_t expires;
  short events;
  size_t used;
  uint32_t reply[HEADER_WORDS + 1 + POOL_MAX_CHUNK];
};
static struct hello identity;

// Executable pins are local operator policy, never supplied by a peer.
// Each line is exactly one lowercase SHA-256 digest in slot order.
static struct {
  struct hello coordinator;
  unsigned char binaries[POOL_NODES][32];
} policy;

static void configure_workers(const char *path) {
  policy.coordinator = identity;
  FILE *file = path ? fopen(path, "rb") : NULL;
  CHECK(!path || file);
  for (unsigned slot = 0; slot < POOL_NODES; slot++) {
    unsigned char *pin = policy.binaries[slot];
    if (!file) {
      memcpy(pin, identity.binary, sizeof(identity.binary));
      continue;
    }
    const char *digits = "0123456789abcdef";
    for (unsigned i = 0; i < sizeof(identity.binary); i++) {
      int a = fgetc(file), b = fgetc(file);
      CHECK(a > 0 && b > 0);
      const char *hi = strchr(digits, a), *lo = strchr(digits, b);
      CHECK(hi && lo);
      pin[i] = (unsigned char)((hi - digits) * 16 + (lo - digits));
    }
    CHECK(fgetc(file) == '\n');
  }
  if (file)
    CHECK(fgetc(file) == EOF && !ferror(file) && !fclose(file));
}
static struct peer peers[POOL_NODES];
static SSL_CTX *context;
static int listener;
static uint32_t generation, shader[16385], shader_bytes;

static int64_t now(void) {
  struct timespec ts;
  CHECK(!clock_gettime(CLOCK_MONOTONIC, &ts));
  return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}
static int await(int fd, short events, int64_t until) {
  struct pollfd p = {fd, events, 0};
  for (;;) {
    int64_t left = until - now();
    if (left <= 0)
      return 0;
    int rc = poll(&p, 1, left);
    if (rc >= 0 || errno != EINTR)
      return rc > 0;
  }
}
static bool retry_io(SSL *s, int rc, int64_t until) {
  int e = SSL_get_error(s, rc);
  if (e != SSL_ERROR_WANT_READ && e != SSL_ERROR_WANT_WRITE)
    return false;
  return await(SSL_get_fd(s), e == SSL_ERROR_WANT_READ ? POLLIN : POLLOUT,
               until);
}
static bool transfer(SSL *s, void *buf, size_t bytes, bool send,
                     int64_t until) {
  unsigned char *p = buf;
  while (bytes) {
    if (now() >= until)
      return false;
    ERR_clear_error();
    int n = send ? SSL_write(s, p, bytes) : SSL_read(s, p, bytes);
    if (n <= 0) {
      if (!retry_io(s, n, until))
        return false;
    } else {
      bytes -= n;
      p += n;
    }
  }
  return true;
}
static void drop(SSL *s) {
  int fd = SSL_get_fd(s);
  SSL_free(s);
  close(fd);
}
static bool handshake(SSL *s, bool server, int64_t until) {
  int on = 1;
  CHECK(!setsockopt(SSL_get_fd(s), IPPROTO_TCP, TCP_NODELAY, &on, sizeof(on)));
  if (!server) {
    SSL_set_hostflags(s, X509_CHECK_FLAG_NO_WILDCARDS |
                             X509_CHECK_FLAG_NEVER_CHECK_SUBJECT);
    CHECK(SSL_set1_host(s, "coordinator.cm5"));
  }
  for (;;) {
    ERR_clear_error();
    int rc = server ? SSL_accept(s) : SSL_connect(s);
    if (rc == 1)
      return SSL_get_verify_result(s) == X509_V_OK &&
             SSL_get0_peer_certificate(s);
    if (!retry_io(s, rc, until))
      return false;
  }
}
static void setup(const char *directory, const char *mode,
                  const char *program) {
  identity.version = WIRE_VERSION;
  if (!strcmp(mode, "v3dv"))
    identity.mode = POOL_V3DV;
  else
    CHECK(!strcmp(mode, "software"));
  FILE *f = fopen("/proc/sys/kernel/random/boot_id", "r");
  CHECK(f && fread(identity.boot, 1, sizeof(identity.boot), f) ==
                 sizeof(identity.boot));
  fclose(f);
  f = fopen("/proc/self/exe", "rb");
  EVP_MD_CTX *digest = EVP_MD_CTX_new();
  CHECK(f && digest && EVP_DigestInit_ex(digest, EVP_sha256(), NULL));
  unsigned char buf[16384];
  size_t n;
  while ((n = fread(buf, 1, sizeof(buf), f)))
    CHECK(EVP_DigestUpdate(digest, buf, n));
  CHECK(!ferror(f) && EVP_DigestFinal_ex(digest, identity.binary, NULL));
  EVP_MD_CTX_free(digest);
  fclose(f);
  if (strcmp(program, "-")) {
    f = fopen(program, "rb");
    CHECK(f);
    shader_bytes = fread(shader, 1, sizeof(shader), f);
    CHECK(feof(f) && !ferror(f) && shader_bytes >= 20 &&
          shader_bytes <= 65536 && !(shader_bytes % 4) &&
          shader[0] == 0x07230203u);
    fclose(f);
  }
  CHECK(EVP_Digest(shader, shader_bytes, identity.program, NULL, EVP_sha256(),
                   NULL));
  context = SSL_CTX_new(TLS_method());
  CHECK(context && SSL_CTX_set_min_proto_version(context, TLS1_3_VERSION));
  SSL_CTX_set_verify(context, SSL_VERIFY_PEER | SSL_VERIFY_FAIL_IF_NO_PEER_CERT,
                     NULL);
  CHECK(SSL_CTX_set_num_tickets(context, 0));
  char path[PATH_MAX];
  CHECK(strlen(directory) + 16 < sizeof(path));
  snprintf(path, sizeof(path), "%s/ca.pem", directory);
  CHECK(SSL_CTX_load_verify_locations(context, path, NULL));
  snprintf(path, sizeof(path), "%s/cert.pem", directory);
  CHECK(SSL_CTX_use_certificate_chain_file(context, path) == 1);
  snprintf(path, sizeof(path), "%s/key.pem", directory);
  CHECK(SSL_CTX_use_PrivateKey_file(context, path, SSL_FILETYPE_PEM) == 1 &&
        SSL_CTX_check_private_key(context));
}

static const char *admit(SSL *s, struct hello *h, int64_t until) {
  if (!handshake(s, true, until) || !transfer(s, h, sizeof(*h), false, until))
    return "authentication";
  if (h->slot >= POOL_NODES)
    return "slot";
  char name[32];
  snprintf(name, sizeof(name), "worker-%u.cm5", h->slot);
  if (X509_check_host(SSL_get0_peer_certificate(s), name, 0,
                      X509_CHECK_FLAG_NO_WILDCARDS |
                          X509_CHECK_FLAG_NEVER_CHECK_SUBJECT,
                      NULL) != 1)
    return "identity";
  if (h->version != WIRE_VERSION || h->mode != identity.mode ||
      memcmp(h->program, identity.program, 32))
    return "profile";
  if (memcmp(h->binary, policy.binaries[h->slot], 32))
    return "binary";
  if (peers[h->slot].tls)
    return "duplicate";
  if (h->mode == POOL_V3DV)
    for (int i = 0; i < POOL_NODES; i++)
      if (peers[i].tls && !memcmp(peers[i].boot, h->boot, sizeof(h->boot)))
        return "boot";
  uint32_t welcome = WIRE_VERSION;
  if (!transfer(s, &welcome, sizeof(welcome), true, until))
    return "welcome";
  peers[h->slot].tls = s;
  memcpy(peers[h->slot].boot, h->boot, sizeof(h->boot));
  return NULL;
}

// No joins during an in-flight map. A replacement gets a fresh connection
// and cannot supply any of the previous connection's completions.
static void join_workers(bool initial) {
  int64_t end = now() + (initial ? DEADLINE : 1500);
  for (;;) {
    unsigned live = 0;
    for (int i = 0; i < POOL_NODES; i++)
      live += peers[i].tls != NULL;
    if (live == POOL_NODES)
      return;
    if (!await(listener, POLLIN, end)) {
      CHECK(!initial && live >= POOL_NODES - 1);
      return;
    }
    int fd = accept4(listener, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
    if (fd < 0 && (errno == EINTR || errno == EAGAIN))
      continue;
    CHECK(fd >= 0);
    SSL *s = SSL_new(context);
    CHECK(s && SSL_set_fd(s, fd));
    struct hello h;
    int64_t until = now() + HELLO_MS;
    const char *reason = admit(s, &h, until < end ? until : end);
    if (reason) {
      fprintf(stderr, "reject %s\n", reason);
      drop(s);
    } else
      fprintf(stderr, "joined %u after map %u\n", h.slot, generation);
  }
}

static void lost(struct work_queue *q, unsigned i) {
  fprintf(stderr, "lost %u map %u offset %u\n", i, generation,
          q->slots[i].h[OFFSET]);
  drop(peers[i].tls);
  peers[i].tls = NULL;
  CHECK(retire_tile(q, &q->slots[i], false));
}
static bool request(struct peer *p, struct slot *s, enum pool_stage stage,
                    const uint32_t *input) {
  uint32_t msg[HEADER_WORDS + 2];
  memcpy(msg, s->h, sizeof(s->h));
  msg[HEADER_WORDS] = stage;
  msg[HEADER_WORDS + 1] = input != NULL;
  p->used = 0;
  p->events = POLLIN;
  p->expires = now() + DEADLINE;
  int64_t until = now() + 3000;
  return transfer(p->tls, msg, sizeof(msg), true, until) &&
         (!input || transfer(p->tls, (void *)(input + s->h[OFFSET]),
                             s->h[LENGTH] * 4, true, until));
}

// Keep partial frames private to the connection. A paused worker must not
// block reading other completions or leave partial words in caller memory.
static void progress(struct work_queue *q, unsigned i, uint32_t *output) {
  struct peer *p = &peers[i];
  struct slot *s = &q->slots[i];
  const size_t header = (HEADER_WORDS + 1) * 4;
  while (now() < p->expires) {
    size_t need = header;
    if (p->used >= header) {
      CHECK(!memcmp(p->reply, s->h, sizeof(s->h)));
      uint32_t status = p->reply[HEADER_WORDS];
      CHECK(status == 0 || (status > 128 && status < 256));
      if (!status)
        need += s->h[LENGTH] * 4;
      if (p->used == need) {
        if (!status) {
          memcpy(output + s->h[OFFSET], p->reply + HEADER_WORDS + 1,
                 need - header);
          checkpoint_save(s->h, output);
#ifdef CM5_POOL_TEST
          if (generation == 5 && q->done == 2 &&
              getenv("CM5_CRASH_COORDINATOR"))
            raise(SIGKILL);
#endif
        }
        CHECK(retire_tile(q, s, !status));
        return;
      }
    }
    ERR_clear_error();
    int n =
        SSL_read(p->tls, (unsigned char *)p->reply + p->used, need - p->used);
    if (n > 0) {
      p->used += n;
      continue;
    }
    int e = SSL_get_error(p->tls, n);
    if (e != SSL_ERROR_WANT_READ && e != SSL_ERROR_WANT_WRITE)
      break;
    p->events = e == SSL_ERROR_WANT_READ ? POLLIN : POLLOUT;
    return;
  }
  fprintf(stderr, "discarded %zu partial bytes at %u completed tiles\n",
          p->used, q->done);
  lost(q, i);
}
void pool_map(enum pool_stage stage, const uint32_t *input, uint32_t *output,
              uint32_t count) {
  CHECK(count >= POOL_CORES * POOL_NODES &&
        count <= POOL_NODES * POOL_MAX_CHUNK && output && input != output);
  CHECK(stage == CPU_ONLY || (stage == CPU_THEN_COMPUTE && shader_bytes));
  if (generation)
    join_workers(false);
  CHECK(++generation);
  struct work_queue q;
  partition(&q, generation, count);
  checkpoint_restore(&q, stage, count, input, output, &policy, sizeof(policy));
#ifdef CM5_BOARD_LOSS
  bool reported = false;
#endif
  while (q.done < q.tiles) {
    struct pollfd fds[POOL_NODES];
    int64_t limit = now() + DEADLINE;
    unsigned live = 0, busy = 0, eligible = 0;
    for (unsigned i = 0; i < POOL_NODES; i++) {
      struct slot *s = &q.slots[i];
      struct peer *p = &peers[i];
      fds[i] = (struct pollfd){-1, POLLIN, 0};
      if (!p->tls)
        continue;
      if (assign_tile(&q, s) && !request(p, s, stage, input)) {
        lost(&q, i);
        continue;
      }
      live++;
      eligible += !s->offline;
      if (!s->h[LENGTH])
        continue;
      fds[i].fd = SSL_get_fd(p->tls);
      fds[i].events = p->events;
      busy++;
      if (p->expires < limit)
        limit = p->expires;
    }
    CHECK(live >= POOL_NODES - 1 && eligible);
    // A write failure on the last slot may have requeued the only tile.
    if (!busy)
      continue;
    int64_t left = limit - now();
    int rc = poll(fds, POOL_NODES, left > 0 ? left : 0);
    if (rc < 0 && errno == EINTR)
      continue;
    CHECK(rc >= 0);
    for (unsigned i = 0; i < POOL_NODES; i++) {
      struct peer *p = &peers[i];
      if (fds[i].fd < 0 || (!fds[i].revents && now() < p->expires))
        continue;
      progress(&q, i, output);
    }
#ifdef CM5_BOARD_LOSS
    // Synchronize the external power cut with actual coordinator state.
    const struct slot *victim = &q.slots[2];
    if (!reported && generation == 5 && q.done + 1 == q.tiles &&
        victim->h[LENGTH] && peers[2].used ==
            (HEADER_WORDS + 1) * 4 + victim->h[LENGTH] * 2) {
      printf("CM5_PENDING 2 %u %u %zu %u\n", generation, victim->h[OFFSET],
             peers[2].used, q.done);
      reported = true;
    }
#endif
  }
  printf("{\"map\":%u,\"tiles\":%u,\"retries\":%u,\"completed\":[", generation,
         q.tiles, q.tail - q.tiles);
  for (int i = 0; i < POOL_NODES; i++)
    printf("%s%u", i ? "," : "", q.slots[i].completed);
  puts("]}");
}

#ifdef CM5_GATEWAY
#include "gateway.h"
#endif

static int worker(int fd, struct sockaddr_in *addr) {
  int64_t until = now() + HELLO_MS;
  int rc = connect(fd, (struct sockaddr *)addr, sizeof(*addr));
  if (rc < 0) {
    CHECK(errno == EINPROGRESS && await(fd, POLLOUT, until));
    int err;
    socklen_t len = sizeof(err);
    CHECK(!getsockopt(fd, SOL_SOCKET, SO_ERROR, &err, &len) && !err);
  }
  SSL *s = SSL_new(context);
  CHECK(s && SSL_set_fd(s, fd));
  CHECK(handshake(s, false, until));
  CHECK(transfer(s, &identity, sizeof(identity), true, until));
  uint32_t welcome = 0;
  CHECK(transfer(s, &welcome, 4, false, until) && welcome == WIRE_VERSION);
  uint32_t *input = malloc(POOL_MAX_CHUNK * 4);
  CHECK(input);
  for (;;) {
    uint32_t msg[HEADER_WORDS + 2];
    until = now() + 120000;
    CHECK(transfer(s, msg, sizeof(msg), false, until));
    if (!msg[MAP])
      break;
    const unsigned n = msg[LENGTH], stage = msg[HEADER_WORDS],
                   has_input = msg[HEADER_WORDS + 1];
    CHECK(msg[MAP] >= generation && n >= POOL_CORES && n <= POOL_MAX_CHUNK &&
          msg[OFFSET] <= POOL_MAX_CHUNK * POOL_NODES - n && msg[ATTEMPT] <= 1 &&
          has_input <= 1);
    CHECK(stage == CPU_ONLY || (stage == CPU_THEN_COMPUTE && shader_bytes));
    generation = msg[MAP];
    until = now() + DEADLINE;
    if (has_input)
      CHECK(transfer(s, input, n * 4, false, until));
#ifdef CM5_GATEWAY
    CHECK(has_input && stage == CPU_ONLY);
    board_tile(msg, input);
    msg[HEADER_WORDS] = 0;
    CHECK(transfer(s, msg, (HEADER_WORDS + 1) * 4, true, until));
    CHECK(transfer(s, input, n * 4, true, until));
#else
    struct child c = start_tile(msg, stage, has_input ? input : NULL,
                                identity.mode, shader, shader_bytes);
    msg[HEADER_WORDS] = collect_tile(c, 0);
#ifdef CM5_BOARD_LOSS
    if (msg[ATTEMPT] && !msg[HEADER_WORDS])
      printf("CM5_RETRY %u %u %u %u\n", identity.slot, generation, msg[OFFSET],
             n);
#endif
#ifdef CM5_POOL_TEST
    const char *fault = getenv("CM5_SUPERVISOR_FAULT");
    if (fault && generation == 5 && !strcmp(fault, "stale"))
      --msg[MAP];
#endif
    CHECK(transfer(s, msg, (HEADER_WORDS + 1) * 4, true, until));
#ifdef CM5_POOL_TEST
    bool pause_compute =
        fault && stage == CPU_THEN_COMPUTE && !strcmp(fault, "pause-compute");
    if (pause_compute ||
        (fault && generation == 5 &&
         (!strcmp(fault, "partial") || !strcmp(fault, "pause")))) {
      CHECK(!msg[HEADER_WORDS]);
      c.page->data[0] ^= 1;
      CHECK(transfer(s, c.page->data, n * 2, true, until));
      fprintf(stderr, "cut slot %u map %u offset %u after %u of %u bytes\n",
              identity.slot, generation, msg[OFFSET], n * 2, n * 4);
      if (pause_compute || !strcmp(fault, "pause"))
        raise(SIGSTOP);
      raise(SIGKILL);
    }
#endif
    if (!msg[HEADER_WORDS])
      CHECK(transfer(s, c.page->data, n * 4, true, until));
    munmap(c.page, sizeof(*c.page));
#endif
  }
#ifdef CM5_GATEWAY
  board_finish();
#endif
  free(input);
  drop(s);
  return 0;
}

static unsigned number(const char *text, unsigned max) {
  char *end;
  unsigned long v = strtoul(text, &end, 10);
  CHECK(*text && !*end && v <= max);
  return v;
}
int main(int argc, char **argv) {
#ifndef CM5_GATEWAY
  if (argc == 2 && !strcmp(argv[1], "--compute"))
    return compute_tile();
#endif
  CHECK(argc == 7 || argc == 8);
  bool server = !strcmp(argv[1], "coordinator");
  CHECK(server ? argc == 7 : argc == 8 && !strcmp(argv[1], "worker"));
  signal(SIGPIPE, SIG_IGN);
  setvbuf(stdout, NULL, _IOLBF, 0);
  setup(argv[4], argv[5], argv[6]);
#ifdef CM5_GATEWAY
  CHECK(identity.mode == POOL_SOFTWARE && !shader_bytes);
#endif
  int fd = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
  CHECK(fd >= 0);
  struct sockaddr_in addr = {.sin_family = AF_INET,
                             .sin_port = htons(number(argv[3], 65535))};
  CHECK(inet_pton(AF_INET, argv[2], &addr.sin_addr) == 1);
  int rc;
  if (server) {
    configure_workers(getenv("CM5_WORKER_DIGESTS"));
    checkpoint_open(getenv("CM5_CHECKPOINT"));
    listener = fd;
    CHECK(!bind(fd, (struct sockaddr *)&addr, sizeof(addr)) && !listen(fd, 16));
    socklen_t len = sizeof(addr);
    CHECK(!getsockname(fd, (struct sockaddr *)&addr, &len));
    printf("{\"port\":%u}\n", ntohs(addr.sin_port));
    join_workers(true);
    rc = pool_main();
    uint32_t finish[HEADER_WORDS + 2] = {0};
    for (int i = 0; i < POOL_NODES; i++)
      if (peers[i].tls) {
        transfer(peers[i].tls, finish, sizeof(finish), true, now() + 1000);
        drop(peers[i].tls);
      }
    close(fd);
    printf("{\"backend\":\"%s\",\"maps\":%u,\"status\":%d}\n", argv[5],
           generation, rc);
  } else {
    identity.slot = number(argv[7], POOL_NODES - 1);
#ifdef CM5_GATEWAY
    board_start();
#else
    CHECK(worker_ready(identity.mode, shader, shader_bytes));
#endif
    rc = worker(fd, &addr);
  }
  SSL_CTX_free(context);
  return rc;
}
