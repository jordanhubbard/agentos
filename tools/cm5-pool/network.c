// SPDX-License-Identifier: BSD-2-Clause
// Trusted Linux compute lab. Each connection belongs to one worker.
// No executable, path, command or shader code is accepted over the network.
#define _GNU_SOURCE
#include "checkpoint.h"
#include "pool.h"
#include "queue.h"
static _Noreturn void abort_pool_session(void);
#include "revocation.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <netinet/tcp.h>
#include <openssl/err.h>
#include <openssl/rand.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>
#include <poll.h>
#include <signal.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/un.h>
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
enum { WIRE_VERSION = 1, CRL_WIRE_VERSION = 2, SYNC_WIRE_VERSION = 3,
       FINISH_VERSION = 4 };
enum { DEADLINE = 30000, HELLO_MS = 3000, SEND_MS = 3000 };
struct hello {
  uint32_t version, mode, slot;
  unsigned char binary[32], program[32], boot[36];
};
_Static_assert(sizeof(struct hello) == 112, "hello layout");
struct peer {
  SSL *tls;
  unsigned char boot[36];
  int64_t expires, write_until;
  uint32_t request[HEADER_WORDS + 2];
  size_t sent;
  short events;
  size_t used;
  uint32_t reply[HEADER_WORDS + 1 + POOL_MAX_CHUNK];
};
static struct hello identity;
static bool synchronized_policy(void) {
  return identity.version == SYNC_WIRE_VERSION || identity.version == FINISH_VERSION;
}
#ifdef CM5_WORKLOAD_LIMITS
#define CM5_BOUND_LAUNCH
// Return the independently acquired scope inside TLS. Only the wire
// identity changes. The saved tile profile retains the program digest.
struct scoped_welcome {
  uint32_t version;
  unsigned char scope[LAUNCH_SCOPE_BYTES];
};
_Static_assert(sizeof(struct scoped_welcome) == 100, "scope welcome");
static struct scoped_welcome admission;
static bool bind_scope(void) {
  if (!launch_scope(admission.scope))
    return false;
  CHECK(synchronized_policy());
  admission.version = identity.version;
#ifdef CM5_FLEET_SCOPE
  // Linux workers may carry a shader. Bind its digest even in CPU mode.
  unsigned char profile[sizeof(identity.program) + LAUNCH_SCOPE_BYTES];
  memcpy(profile, identity.program, sizeof(identity.program));
  memcpy(profile + sizeof(identity.program), admission.scope, LAUNCH_SCOPE_BYTES);
  CHECK(EVP_Digest(profile, sizeof(profile), identity.program, NULL,
                   EVP_sha256(), NULL));
#else
  CHECK(EVP_Digest(admission.scope, sizeof(admission.scope), identity.program,
                   NULL, EVP_sha256(), NULL));
#endif
  return true;
}
#endif

// Executable pins are local operator policy, never supplied by a peer.
// Each line is exactly one lowercase SHA-256 digest in slot order.
static struct {
  struct hello coordinator;
  unsigned char binaries[POOL_NODES][32];
  // Checkpoints bind the exact leaf certificates, in role order.
  struct member_roster roster;
} policy;
static bool restored_roster;
// Retain each verified path across disconnects. The leaf pointers borrow
// the first element of the corresponding chain.
static STACK_OF(X509) *member_chains[POOL_NODES];
static X509 *members[POOL_NODES];

static bool fingerprint(X509 *cert, unsigned char out[32]) {
  unsigned n = 0;
  return cert && X509_digest(cert, EVP_sha256(), out, &n) == 1 && n == 32;
}

// A copied policy directory has an independent flock. As with checkpoint
// job claims, retain an unlistened Linux abstract socket until process exit.
// Only cooperating persistent workers in this network namespace participate.
static void claim_worker(const unsigned char leaf[32]) {
  static const char prefix[] = "\0agentos.cm5.worker.";
  struct sockaddr_un addr = {.sun_family = AF_UNIX};
  enum { offset = sizeof(prefix) - 1, bytes = offset + 32 };
  _Static_assert(bytes <= sizeof(addr.sun_path), "worker claim name too long");
  memcpy(addr.sun_path, prefix, offset);
  memcpy(addr.sun_path + offset, leaf, 32);
  int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  CHECK(fd >= 0);
  if (bind(fd, (struct sockaddr *)&addr,
           offsetof(struct sockaddr_un, sun_path) + bytes)) {
    fprintf(stderr, "worker identity %s\n",
            errno == EADDRINUSE ? "already active" : "claim failed");
    exit(2);
  }
}

static bool independent_keys(X509 *a, X509 *b) {
  if (!a || !b)
    return false;
  EVP_PKEY *ka = X509_get0_pubkey(a), *kb = X509_get0_pubkey(b);
  // Fail closed for unsupported comparisons, even across key types.
  return ka && kb && EVP_PKEY_eq(ka, kb) == 0;
}

// X509_check_host alone also accepts a certificate naming several slots.
static bool role_leaf(X509 *cert, const char *name) {
  if (!cert || X509_check_ca(cert) != 0)
    return false;
  GENERAL_NAMES *names =
      X509_get_ext_d2i(cert, NID_subject_alt_name, NULL, NULL);
  bool single = names && sk_GENERAL_NAME_num(names) == 1 &&
                sk_GENERAL_NAME_value(names, 0)->type == GEN_DNS;
  GENERAL_NAMES_free(names);
  return single && X509_check_host(cert, name, 0,
                                   X509_CHECK_FLAG_NO_WILDCARDS |
                                       X509_CHECK_FLAG_NEVER_CHECK_SUBJECT,
                                   NULL) == 1;
}

static void release_members(void) {
  for (unsigned i = 0; i < POOL_NODES; ++i)
    sk_X509_pop_free(member_chains[i], X509_free);
}

static FILE *open_regular_input(const char *path) {
  // Reject pipes without waiting for a writer. Validate the descriptor
  // we parse so a path replacement cannot change the object afterward.
  int fd = open(path, O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOFOLLOW | O_NOCTTY);
  CHECK(fd >= 0);
  struct stat st;
  CHECK(!fstat(fd, &st) && S_ISREG(st.st_mode));
  FILE *file = fdopen(fd, "rb");
  CHECK(file);
  return file;
}

static void configure_workers(const char *path) {
  policy.coordinator = identity;
  // Only the persisted profile changes. Live peer boot checks keep
  // using the real identity. The random job ID is in policy.roster.
  if (getenv("CM5_CHECKPOINT_SCOPE")) {
    memset(policy.coordinator.boot, 0, sizeof(policy.coordinator.boot));
    memcpy(policy.coordinator.boot, "members.job.v1", sizeof("members.job.v1"));
  }
  FILE *file = path ? open_regular_input(path) : NULL;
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
// TLS authenticates at handshake. Recheck the local leaf and the verified
// peer path at work boundaries, including after a blocked write resumes.
static bool current_cert(const X509 *cert, time_t at) {
  return cert && X509_cmp_time(X509_get0_notBefore(cert), &at) < 0 &&
         X509_cmp_time(X509_get0_notAfter(cert), &at) > 0;
}
static bool chain_current(STACK_OF(X509) *chain, time_t at) {
  int count = sk_X509_num(chain);
  bool valid = count > 0;
  for (int i = 0; valid && i < count; ++i)
    valid = current_cert(sk_X509_value(chain, i), at);
  return valid;
}
static bool credentials_current(SSL *s) {
  time_t at = time(NULL);
  return at != (time_t)-1 && current_cert(SSL_get_certificate(s), at) &&
         chain_current(SSL_get0_verified_chain(s), at);
}

// Cached tiles bind the roster, without per-tile attribution. For fresh
// maps retain every contributor, including those that later disconnected.
static void authorize_results(const char *operation, const struct work_queue *q) {
  X509 *local = SSL_CTX_get0_certificate(context);
  X509 *contributors[POOL_NODES];
  unsigned count = 0;
  for (unsigned i = 0; i < POOL_NODES; ++i)
    if (!q || q->slots[i].completed)
      contributors[count++] = members[i];
  CHECK(count);
  if (!revocation_allowed_set(SSL_CTX_get_cert_store(context), local,
                              contributors, count)) {
#ifdef CM5_ARM_PUBLISH
    fprintf(stderr, "CM5_PUBLISH denied %llu\n", (unsigned long long)latest.number);
#endif
    fprintf(stderr, "revocation policy denied before %s\n", operation);
    abort_pool_session();
  }
  time_t at = time(NULL);
  bool valid = at != (time_t)-1 && current_cert(local, at);
  for (unsigned i = 0; valid && i < POOL_NODES; ++i)
    if (!q || q->slots[i].completed)
      valid = chain_current(member_chains[i], at);
  if (!valid) {
    fprintf(stderr, "credential expired before %s\n", operation);
    abort_pool_session();
  }
}
static void authorize_restore(void) { authorize_results("restore", NULL); }
enum session_status { SESSION_VALID, SESSION_EXPIRED, SESSION_DENIED };
static enum session_status check_session(SSL *s) {
  if (!credentials_current(s))
    return SESSION_EXPIRED;
  X509 *peer = SSL_get0_peer_certificate(s);
  if (!peer || !revocation_allowed(SSL_CTX_get_cert_store(context),
                                   SSL_get_certificate(s), peer))
    return SESSION_DENIED;
  // A signed list can require durable writes between checking our leaf
  // and checking the peer. Sample the clock again after the entire refresh.
  if (crl_path && !credentials_current(s))
    return SESSION_EXPIRED;
  return SESSION_VALID;
}
static void require_current(SSL *s, const char *operation) {
  enum session_status status = check_session(s);
  if (status == SESSION_EXPIRED) {
    fprintf(stderr, "credential expired before %s\n", operation);
    abort_pool_session();
  }
  if (status != SESSION_VALID) {
#ifdef CM5_ARM_ROTATE
    fprintf(stderr, "CM5_REFRESH denied %llu\n", (unsigned long long)latest.number);
#endif
    fprintf(stderr, "revocation policy denied before %s\n", operation);
    abort_pool_session();
  }
}
static bool transfer(SSL *s, void *buf, size_t bytes, bool send,
                     int64_t until) {
  unsigned char *p = buf;
  while (bytes) {
    if (now() >= until)
      return false;
    if (send) {
      require_current(s, "send");
      if (now() >= until)
        return false;
    }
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
  return now() < until;
}

// Commands may span records. Only check after the complete frame,
// including any payload, before acting on a valid prefix. Like the
// coordinator's reply checks this covers already decrypted plaintext.
static void require_frame_end(SSL *s, const char *kind) {
  if (SSL_pending(s)) {
    fprintf(stderr, "rejected %s trailing data\n", kind);
    exit(2);
  }
}

// Version 3 reserves a nonzero control tag on map zero. Like the tile
// protocol these six words use the little-endian Linux lab ABI.
enum { LIST_TAG = 0x43524c33 };
struct list_ack {
  uint32_t tag, map, slot;
  unsigned char digest[32];
};
_Static_assert(sizeof(struct list_ack) == 44, "policy acknowledgement layout");

static void notify_incomplete_roster(SSL *failed) {
  // A relay may keep TCP open after exit. Send close_notify once per
  // nonblocking socket. Never wait for a peer to respond.
  for (unsigned i = 0; i < POOL_NODES; ++i)
    if (peers[i].tls && peers[i].tls != failed)
      (void)SSL_shutdown(peers[i].tls);
}

static _Noreturn void abort_pool_session(void) {
  notify_incomplete_roster(NULL);
  exit(2);
}

static void distribute_list(void) {
  static unsigned char data[CRL_LIMIT];
#ifdef CM5_POOL_TEST
  if (generation == 2 && getenv("CM5_STOP_DISTRIBUTION")) {
    fprintf(stderr, "paused before policy distribution 2\n");
    raise(SIGSTOP);
  }
#endif
#ifdef CM5_ARM_SYNC
  if (generation == 2)
    CHECK(!rename("/keys/next.der", crl_path));
#endif
  size_t size = read_list(crl_path, data);
  if (!verify_list(SSL_CTX_get_cert_store(context),
                   SSL_CTX_get0_certificate(context), members, POOL_NODES,
                   data, size, &latest)) {
    fprintf(stderr, "revocation policy denied before distribution map %u\n",
            generation);
    abort_pool_session();
  }
  struct crl_revision snapshot = latest;
  // Keep authenticated revision advancement above, even on denial.
  // A missing slot is already known after the rejoin window. Do not
  // start delivering a new map's policy to just the earlier slots.
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    if (!peers[i].tls) {
      fprintf(stderr, "policy distribution denied map %u missing slot %u\n",
              generation, i);
      notify_incomplete_roster(NULL);
      exit(2);
    }
  }
#ifdef CM5_POOL_TEST
  // Exercise worker verification against a sender that substitutes
  // another file on the authenticated channel.
  const char *substitute = getenv("CM5_TEST_DELIVERY");
  if (substitute) {
    size = read_list(substitute, data);
    CHECK(size);
  }
#endif
  int64_t until = now() + DEADLINE;
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    SSL *s = peers[i].tls;
    uint32_t msg[] = {0, LIST_TAG, (uint32_t)size, generation, i, 0};
    size_t bytes = size;
#ifdef CM5_POOL_TEST
    if (!i && getenv("CM5_LIST_TAIL")) {
      CHECK(size < sizeof(data));
      data[bytes++] = 0;
    }
#endif
    CHECK(s && transfer(s, msg, sizeof(msg), true, until) &&
          transfer(s, data, bytes, true, until));
  }
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    SSL *s = peers[i].tls;
    struct list_ack ack;
    if (!transfer(s, &ack, sizeof(ack), false, until) ||
        ack.tag != LIST_TAG || ack.map != generation || ack.slot != i ||
        memcmp(ack.digest, snapshot.hash, sizeof(ack.digest)) || SSL_pending(s)) {
      fprintf(stderr, "policy acknowledgement failed slot %u map %u\n", i,
              generation);
      notify_incomplete_roster(s);
      exit(2);
    }
    require_current(s, "policy acknowledgement");
  }
  CHECK(latest.number == snapshot.number && now() < until);
  printf("CM5_POLICY ready %u %llu %u\n", generation,
         (unsigned long long)snapshot.number, POOL_NODES);
}

static const char *coordinator_pin;
#ifdef CM5_GATEWAY
static void board_start(int64_t until);
#endif

static void receive_list(SSL *s, const uint32_t *msg, uint32_t *map,
                         int64_t until) {
  uint32_t size = msg[LENGTH], next = msg[ATTEMPT];
  CHECK(size && size <= CRL_LIMIT && next > *map &&
        msg[HEADER_WORDS] == identity.slot && !msg[HEADER_WORDS + 1]);
#ifdef CM5_WORKLOAD_LIMITS
  if (!pool_profile(next).count) {
    fprintf(stderr, "rejected policy outside workload map %u\n", next);
    exit(2);
  }
#endif
  CHECK(transfer(s, received_list, size, false, until));
  require_frame_end(s, "policy");
#ifdef CM5_POOL_TEST
  if (!identity.slot && getenv("CM5_BAD_LIST"))
    received_list[size - 1] ^= 1;
#endif
  received_size = size;
  if (check_session(s) != SESSION_VALID) {
    fprintf(stderr, "policy rejected slot %u map %u local %llu received %llu\n",
            identity.slot, next, (unsigned long long)latest.number,
            (unsigned long long)received_revision.number);
    exit(2);
  }
#ifdef CM5_GATEWAY
  // A bound gateway must authenticate the peer and its first signed
  // policy before touching the board. Readiness is part of the policy
  // barrier, not the short TLS hello. Never acknowledge a failed probe.
  if (coordinator_pin && !*map) {
    CHECK(now() < until);
    board_start(until);
    require_current(s, "board readiness");
  }
#elif defined(CM5_FLEET_SCOPE)
  // A spent start alone cannot authorize even a local compute probe.
  // All peers must acknowledge readiness before the first dispatch.
  if (!*map) {
    CHECK(now() < until);
    printf("CM5_PROBE begin %u %llu %u\n", next,
           (unsigned long long)received_revision.number, identity.slot);
    CHECK(worker_ready(identity.mode, shader, shader_bytes));
    require_current(s, "compute readiness");
    CHECK(now() < until);
  }
#endif
  struct list_ack ack = {.tag = LIST_TAG, .map = next, .slot = identity.slot};
  memcpy(ack.digest, received_revision.hash, sizeof(ack.digest));
#ifdef CM5_POOL_TEST
  const char *fault = getenv("CM5_BAD_ACK");
  if (!identity.slot && fault) {
    if (!strcmp(fault, "missing"))
      exit(2);
    if (!strcmp(fault, "slot"))
      ++ack.slot;
    else if (!strcmp(fault, "map"))
      --ack.map;
    else
      ack.digest[0] ^= 1;
  }
#endif
  CHECK(transfer(s, &ack, sizeof(ack), true, until));
  *map = next;
  printf("CM5_POLICY applied %u %llu %u\n", next,
         (unsigned long long)received_revision.number, identity.slot);
}

static void drop(SSL *s) {
  int fd = SSL_get_fd(s);
  SSL_free(s);
  close(fd);
}
// Authorization of a later finish frame may abort the entire session.
// Remove this connection from the shutdown walk before releasing it.
static void drop_peer(unsigned i) {
  SSL *s = peers[i].tls;
  peers[i].tls = NULL;
  drop(s);
}
// A worker handles one coordinator connection per process. Check the
// issuer-selected leaf during TLS verification, before sending the hello.
static int verify_coordinator(int ok, X509_STORE_CTX *chain) {
  if (!ok || X509_STORE_CTX_get_error_depth(chain) != 0)
    return ok;
  unsigned char hash[32];
  char text[65];
  if (fingerprint(X509_STORE_CTX_get_current_cert(chain), hash)) {
    for (unsigned i = 0; i < sizeof(hash); ++i)
      snprintf(text + 2 * i, 3, "%02x", (unsigned)hash[i]);
    if (!strcmp(text, coordinator_pin))
      return 1;
  }
  fprintf(stderr, "worker rejected coordinator grant mismatch\n");
  X509_STORE_CTX_set_error(chain, X509_V_ERR_APPLICATION_VERIFICATION);
  return 0;
}

static bool handshake(SSL *s, int64_t until) {
  int on = 1;
  CHECK(!setsockopt(SSL_get_fd(s), IPPROTO_TCP, TCP_NODELAY, &on, sizeof(on)));
  SSL_set_hostflags(s, X509_CHECK_FLAG_NO_WILDCARDS |
                           X509_CHECK_FLAG_NEVER_CHECK_SUBJECT);
  CHECK(SSL_set1_host(s, "coordinator.cm5"));
  for (;;) {
    ERR_clear_error();
    int rc = SSL_connect(s);
    if (rc == 1) {
      X509 *server = SSL_get0_peer_certificate(s);
      return SSL_get_verify_result(s) == X509_V_OK &&
             role_leaf(server, "coordinator.cm5") &&
             independent_keys(server, SSL_get_certificate(s));
    }
    if (!retry_io(s, rc, until))
      return false;
  }
}
// Keep the checked regular file open while OpenSSL's file APIs reopen
// that inode. A path swap cannot redirect parsing to a pipe or new file.
// Linux procfs is already required for the executable and boot identity.
static FILE *credential_path(const char *directory, const char *leaf,
                             char path[PATH_MAX]) {
  int n = snprintf(path, PATH_MAX, "%s/%s", directory, leaf);
  CHECK(n > 0 && n < PATH_MAX);
  FILE *file = open_regular_input(path);
  n = snprintf(path, PATH_MAX, "/proc/self/fd/%d", fileno(file));
  CHECK(n > 0 && n < PATH_MAX);
  return file;
}

// The service has no interactive credential channel. Refuse password
// requests even when a management terminal is attached.
static int refuse_password(char *buf, int size, int writing, void *userdata) {
  (void)buf;
  (void)size;
  (void)writing;
  (void)userdata;
  return -1;
}

static void setup(const char *directory, const char *mode,
                  const char *program) {
  crl_path = getenv("CM5_CRL");
  identity.version = crl_path ? CRL_WIRE_VERSION : WIRE_VERSION;
  const char *sync = getenv("CM5_CRL_SYNC");
  if (sync) {
    CHECK(crl_path && !strcmp(sync, "1"));
    identity.version = SYNC_WIRE_VERSION;
  }
  const char *confirm = getenv("CM5_FINISH_ACK");
  if (confirm) {
    CHECK(sync && !strcmp(confirm, "1"));
    identity.version = FINISH_VERSION;
  }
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
    f = open_regular_input(program);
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
  SSL_CTX_set_default_passwd_cb(context, refuse_password);
  SSL_CTX_set_verify(context, SSL_VERIFY_PEER | SSL_VERIFY_FAIL_IF_NO_PEER_CERT,
                     NULL);
  CHECK(SSL_CTX_set_num_tickets(context, 0));
  char path[PATH_MAX];
  f = credential_path(directory, "ca.pem", path);
  CHECK(SSL_CTX_load_verify_locations(context, path, NULL));
  CHECK(!fclose(f));
  f = credential_path(directory, "cert.pem", path);
  CHECK(SSL_CTX_use_certificate_chain_file(context, path) == 1);
  CHECK(!fclose(f));
  f = credential_path(directory, "key.pem", path);
  CHECK(SSL_CTX_use_PrivateKey_file(context, path, SSL_FILETYPE_PEM) == 1 &&
        SSL_CTX_check_private_key(context));
  CHECK(!fclose(f));
}

static const char *validate_hello(SSL *s, const struct hello *h) {
  if (h->slot >= POOL_NODES)
    return "slot";
  char name[32];
  snprintf(name, sizeof(name), "worker-%u.cm5", h->slot);
  X509 *cert = SSL_get0_peer_certificate(s);
  if (!role_leaf(cert, name))
    return "identity";
  if (h->version != identity.version || h->mode != identity.mode ||
      memcmp(h->program, identity.program, 32))
    return "profile";
  if (memcmp(h->binary, policy.binaries[h->slot], 32))
    return "binary";
  if (peers[h->slot].tls)
    return "duplicate";
  if (restored_roster || members[h->slot]) {
    unsigned char digest[32];
    if (!fingerprint(cert, digest) ||
        memcmp(policy.roster.workers[h->slot], digest, sizeof(digest)))
      return "credential";
  }
  if (!independent_keys(cert, SSL_get_certificate(s)))
    return "shared-key";
  for (unsigned i = 0; i < POOL_NODES; ++i)
    if (i != h->slot && members[i] && !independent_keys(cert, members[i]))
      return "shared-key";
  if (h->mode == POOL_V3DV)
    for (int i = 0; i < POOL_NODES; i++)
      if (peers[i].tls && !memcmp(peers[i].boot, h->boot, sizeof(h->boot)))
        return "boot";
  return NULL;
}

enum { JOIN_LIMIT = 2 * POOL_NODES };
struct pending_join {
  SSL *tls;
  int64_t expires;
  struct hello hello;
  size_t used;
};

// NULL leaves the socket pending or transfers ownership to peers[].
// The accept state lets SSL_read drive TLS before any application bytes.
static const char *advance_join(struct pending_join *j, struct pollfd *p) {
  SSL *s = j->tls;
  const struct hello *h = &j->hello;
  const void *welcome = &identity.version;
  int welcome_bytes = sizeof(identity.version);
#ifdef CM5_BOUND_LAUNCH
  welcome = &admission;
  welcome_bytes = sizeof(admission);
#endif
#ifdef CM5_POOL_TEST
  const char *scenario = getenv("CM5_INVALID_REQUESTS");
  if (scenario && !strcmp(scenario, "welcome-tail")) {
    static uint32_t padded[2];
    padded[0] = identity.version;
    welcome = padded;
    welcome_bytes = sizeof(identity.version) + 1;
  }
#endif
  int rc;
  while (j->used < sizeof(*h)) {
    if (now() >= j->expires)
      return "timeout";
    ERR_clear_error();
    rc =
        SSL_read(s, (unsigned char *)&j->hello + j->used, sizeof(*h) - j->used);
    if (rc <= 0)
      goto retry;
    j->used += rc;
  }
  // The hello must end on a record boundary. Leftover plaintext may
  // never make the socket readable again and must not pin this slot.
  if (SSL_pending(s))
    return "extra-hello";
  if (!SSL_is_init_finished(s) || SSL_get_verify_result(s) != X509_V_OK ||
      !SSL_get0_peer_certificate(s))
    return "authentication";
  // Recheck availability on every write retry. Another connection
  // could have taken the slot or boot identity while we were polling.
  const char *reason = validate_hello(s, h);
  if (reason)
    return reason;
  enum session_status status = check_session(s);
  if (status == SESSION_EXPIRED)
    return "expiry";
  if (status != SESSION_VALID)
    return "revocation";
  if (now() >= j->expires)
    return "timeout";
  ERR_clear_error();
  rc = SSL_write(s, welcome, welcome_bytes);
  if (rc <= 0)
    goto retry;
  if (rc != welcome_bytes)
    return "welcome";
  STACK_OF(X509) *chain = X509_chain_up_ref(SSL_get0_verified_chain(s));
  CHECK(chain && sk_X509_num(chain) > 0 &&
        X509_cmp(sk_X509_value(chain, 0), SSL_get0_peer_certificate(s)) == 0);
  if (!members[h->slot] && !restored_roster)
    CHECK(fingerprint(sk_X509_value(chain, 0), policy.roster.workers[h->slot]));
  sk_X509_pop_free(member_chains[h->slot], X509_free);
  member_chains[h->slot] = chain;
  members[h->slot] = sk_X509_value(chain, 0);
  peers[h->slot].tls = s;
  memcpy(peers[h->slot].boot, h->boot, sizeof(h->boot));
  j->tls = NULL;
  fprintf(stderr, "joined %u after map %u\n", h->slot, generation);
  return NULL;

retry:
  switch (SSL_get_error(s, rc)) {
  case SSL_ERROR_WANT_READ:
    p->events = POLLIN;
    return NULL;
  case SSL_ERROR_WANT_WRITE:
    p->events = POLLOUT;
    return NULL;
  default:
    return j->used == sizeof(*h) ? "welcome" : "authentication";
  }
}

// No joins during an in-flight map. A replacement gets a fresh connection
// and cannot supply any of the previous connection's completions.
static void join_workers(bool initial) {
  int64_t end = now() + (initial ? DEADLINE : 1500);
  unsigned live = 0;
  for (int i = 0; i < POOL_NODES; i++)
    live += peers[i].tls != NULL;
  unsigned rejected = 0, capacity = 0, abandoned = 0;
  struct pending_join pending[JOIN_LIMIT] = {0};
  enum { IDLE = JOIN_LIMIT + 1, FD_COUNT = IDLE + POOL_NODES };
  struct pollfd fds[FD_COUNT];
  fds[JOIN_LIMIT] = (struct pollfd){listener, POLLIN, 0};
  for (unsigned i = 0; i < JOIN_LIMIT; ++i)
    fds[i] = (struct pollfd){-1, POLLIN, 0};
  for (;;) {
    bool buffered = false;
    // A welcome can precede the last join by most of the admission
    // window. Watch existing slots too, including unsolicited replies.
    for (unsigned i = 0; i < POOL_NODES; ++i) {
      int fd = peers[i].tls ? SSL_get_fd(peers[i].tls) : -1;
      if (peers[i].tls && SSL_pending(peers[i].tls))
        buffered = true;
      fds[IDLE + i] = (struct pollfd){fd, POLLIN | POLLRDHUP, 0};
    }
    int64_t until = end;
    for (unsigned i = 0; i < JOIN_LIMIT; ++i)
      if (pending[i].tls && pending[i].expires < until)
        until = pending[i].expires;
    int64_t start = now();
    // One final nonblocking check includes a newly admitted sixth worker.
    int wait = !buffered && live < POOL_NODES && until > start
                   ? until - start
                   : 0;
    int rc = poll(fds, FD_COUNT, wait);
    if (rc < 0 && errno == EINTR)
      continue;
    CHECK(rc >= 0);
    for (unsigned i = 0; i < POOL_NODES; ++i) {
      SSL *s = peers[i].tls;
      if (!s)
        continue;
      short events = fds[IDLE + i].revents;
      bool closed = events & (POLLRDHUP | POLLHUP | POLLERR | POLLNVAL);
      bool unexpected = SSL_pending(s) > 0;
      if (!closed && !unexpected && (events & POLLIN)) {
        // Allow TLS control traffic. No application byte is valid
        // until an assignment. Never wait on an idle peer here.
        unsigned char byte;
        ERR_clear_error();
        int n = SSL_peek(s, &byte, 1);
        unexpected = n > 0;
        closed = !unexpected && SSL_get_error(s, n) != SSL_ERROR_WANT_READ;
      }
      if (closed || unexpected) {
        fprintf(stderr, "%s %u after map %u\n",
                unexpected ? "unexpected input" : "disconnected", i, generation);
        drop_peer(i);
        --live;
      }
    }
    if (live == POOL_NODES || now() >= end)
      break;
    unsigned free_slot = JOIN_LIMIT;
    for (unsigned i = 0; i < JOIN_LIMIT && live < POOL_NODES; ++i) {
      struct pending_join *j = &pending[i];
      if (j->tls) {
        const char *reason = NULL;
        if (now() >= j->expires)
          reason = "timeout";
        else if (fds[i].revents)
          reason = advance_join(j, &fds[i]);
        if (reason) {
          if (++rejected <= JOIN_LIMIT)
            fprintf(stderr, "reject %s\n", reason);
          drop(j->tls);
          j->tls = NULL;
        } else if (!j->tls)
          ++live;
      }
      if (!j->tls) {
        fds[i].fd = -1;
        free_slot = i;
      }
    }
    if (live == POOL_NODES || !(fds[JOIN_LIMIT].revents & POLLIN))
      continue;
    int fd = accept4(listener, NULL, NULL, SOCK_CLOEXEC | SOCK_NONBLOCK);
    if (fd < 0 && (errno == EINTR || errno == EAGAIN || errno == ECONNABORTED))
      continue;
    CHECK(fd >= 0);
    int on = 1;
    if (free_slot == JOIN_LIMIT) {
      ++capacity;
      close(fd);
      continue;
    }
    if (setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof(on))) {
      ++rejected;
      close(fd);
      continue;
    }
    SSL *s = SSL_new(context);
    CHECK(s && SSL_set_fd(s, fd));
    SSL_set_accept_state(s);
    until = now() + HELLO_MS;
    pending[free_slot] =
        (struct pending_join){.tls = s, .expires = until < end ? until : end};
    fds[free_slot] = (struct pollfd){fd, POLLIN, 0};
  }
  for (unsigned i = 0; i < JOIN_LIMIT; ++i) {
    if (pending[i].tls) {
      drop(pending[i].tls);
      ++abandoned;
    }
  }
  if (capacity || abandoned || rejected > JOIN_LIMIT)
    fprintf(stderr, "admission map=%u rejected=%u capacity=%u incomplete=%u\n",
            generation, rejected, capacity, abandoned);
  if (initial && live != POOL_NODES) {
    fprintf(stderr, "initial admission denied live=%u rejected=%u map=%u\n",
            live, rejected, generation);
    notify_incomplete_roster(NULL);
  }
  if (live != POOL_NODES)
    CHECK(!initial && live >= POOL_NODES - 1);
}

static void lost(struct work_queue *q, unsigned i) {
  fprintf(stderr, "lost %u map %u offset %u\n", i, generation,
          q->slots[i].h[OFFSET]);
  drop_peer(i);
  CHECK(retire_tile(q, &q->slots[i], false));
}
static void request(struct peer *p, struct slot *s, enum pool_stage stage,
                    const uint32_t *input) {
#ifdef CM5_POOL_TEST
  if (p == peers + 1 && generation == 5 && getenv("CM5_SMALL_SEND")) {
    int size = 2048;
    CHECK(!setsockopt(SSL_get_fd(p->tls), SOL_SOCKET, SO_SNDBUF, &size,
                      sizeof(size)));
  }
#endif
#ifdef CM5_FIELD_RETRY
  if (s->h[ATTEMPT])
    printf("CM5_FIELD retry %td %u %u %u\n", p - peers, s->h[MAP],
           s->h[OFFSET], s->h[ATTEMPT]);
#endif
  memcpy(p->request, s->h, sizeof(s->h));
  p->request[HEADER_WORDS] = stage;
  p->request[HEADER_WORDS + 1] = input != NULL;
  p->used = p->sent = 0;
  p->events = POLLOUT;
  int64_t start = now();
  p->expires = start + DEADLINE;
  p->write_until = start + SEND_MS;
}

static int64_t deadline(const struct peer *p) {
  return p->write_until ? p->write_until : p->expires;
}

// Preserve the exact buffer and length across OpenSSL WANT retries.
static bool transmit(struct peer *p, const uint32_t *input) {
  size_t header = sizeof(p->request);
  size_t end = header + (input ? p->request[LENGTH] * sizeof(*input) : 0);
  while (p->sent < end) {
    if (now() >= p->write_until)
      return false;
#ifdef CM5_POOL_TEST
    // Map three generates input locally. The header alone authorizes work.
    if (p == peers + 5 && generation == 3 && !input && !p->sent &&
        !p->request[ATTEMPT] && getenv("CM5_STOP_SEND")) {
      fprintf(stderr, "paused before sending to slot 5\n");
      raise(SIGSTOP);
    }
#endif
    require_current(p->tls, "dispatch");
    // Signed-list reads and durable revision updates may block. They
    // consume the original send budget even when the socket is writable.
    if (now() >= p->write_until)
      return false;
    bool first = p->sent < header;
    const unsigned char *data =
        first ? (const unsigned char *)p->request + p->sent
              : (const unsigned char *)(input + p->request[OFFSET]) +
                    (p->sent - header);
    ERR_clear_error();
    int n = SSL_write(p->tls, data, (first ? header : end) - p->sent);
    if (n > 0) {
      p->sent += n;
      continue;
    }
    int e = SSL_get_error(p->tls, n);
    if (e != SSL_ERROR_WANT_READ && e != SSL_ERROR_WANT_WRITE)
      return false;
    p->events = e == SSL_ERROR_WANT_READ ? POLLIN : POLLOUT;
    return true;
  }
  if (now() >= p->write_until)
    return false;
  p->write_until = 0;
  p->events = POLLIN;
  return true;
}

static _Noreturn void abort_reply(const char *reason, unsigned i,
                                  const struct slot *s) {
  fprintf(stderr, "%s slot %u map %u offset %u attempt %u\n", reason, i,
          s->h[MAP], s->h[OFFSET], s->h[ATTEMPT]);
  // A rejected success reply leaves even its sender waiting for work.
  // Only an explicit rejection retires its own sender.
  notify_incomplete_roster(NULL);
  exit(2);
}

// Keep partial frames private to the connection. A paused worker must not
// block reading other completions or leave partial words in caller memory.
static void progress(struct work_queue *q, unsigned i, const uint32_t *input,
                     uint32_t *output) {
  struct peer *p = &peers[i];
  struct slot *s = &q->slots[i];
  const size_t header = (HEADER_WORDS + 1) * 4;
  while (now() < p->expires) {
    size_t need = header;
    if (p->used >= header) {
      if (memcmp(p->reply, s->h, sizeof(s->h)))
        abort_reply("mismatched reply", i, s);
      uint32_t status = p->reply[HEADER_WORDS];
#ifdef CM5_TEST_DEVICE_LOSS
      if (status == 1 && i == 2 && generation == 2) {
        // Use another canonical range to avoid the overlap guard.
        CHECK(input && s->h[OFFSET] == 16384 && s->h[LENGTH] == 8192);
        uint32_t next[HEADER_WORDS + 2], response[HEADER_WORDS + 1];
        memcpy(next, p->request, sizeof(next));
        next[OFFSET] = 0;
        int64_t end = now() + 10000;
        bool replied =
            transfer(p->tls, next, sizeof(next), true, end) &&
            transfer(p->tls, (void *)input, 8192 * sizeof(*input), true, end) &&
            transfer(p->tls, response, sizeof(response), false, end);
        CHECK(now() < end);
        if (replied) {
          CHECK(!memcmp(response, next, sizeof(s->h)));
          fprintf(stderr, "second receipt after rejection status %u\n",
                  response[HEADER_WORDS]);
        } else {
          fprintf(stderr, "slot 2 closed after refusal map 2 offset 16384\n");
        }
      }
#endif
      if (status == 1) {
        fprintf(stderr, "terminal rejection slot %u map %u offset %u attempt %u\n",
                i, generation, s->h[OFFSET], s->h[ATTEMPT]);
        notify_incomplete_roster(p->tls);
        exit(2);
      }
      if (status && !tile_retryable(status))
        abort_reply("invalid status", i, s);
      if (!status)
        need += s->h[LENGTH] * 4;
      if (p->used == need) {
        // A slot has one outstanding request. Any plaintext left in
        // this record exceeds the success payload or retry header.
        if (SSL_pending(p->tls))
          abort_reply("extra reply data", i, s);
        require_current(p->tls, "receipt");
        if (now() >= p->expires)
          break;
        if (!status) {
          if (!pool_verify(p->request[HEADER_WORDS], input, s->h[OFFSET],
                           p->reply + HEADER_WORDS + 1, s->h[LENGTH]))
            abort_reply("invalid result", i, s);
#ifdef CM5_POOL_TEST
          const char *pause = getenv("CM5_PAUSE_ACCEPTANCE");
          if (!i && pause && generation == strtoul(pause, NULL, 10)) {
            fprintf(stderr, "verified slot 0 map %u offset %u before acceptance\n",
                    generation, s->h[OFFSET]);
            raise(SIGSTOP);
          }
          if (generation == 1 && !s->h[ATTEMPT] && q->done + 1 == q->tiles &&
              getenv("CM5_STOP_LAST")) {
            fprintf(stderr, "paused after verifying slot %u offset %u\n", i,
                    s->h[OFFSET]);
            raise(SIGSTOP);
          }
#endif
#ifdef CM5_ARM_ROTATE
          // The private ARM lab stages a second signed list in the
          // coordinator initramfs only. Replace it while output is private.
          bool rotate = i == 2 && generation == 1 && latest.number == 16;
          if (rotate) {
            CHECK(!s->h[ATTEMPT] && !rename("/keys/next.der", crl_path));
            printf("CM5_REFRESH verified %u %u %u %u\n", i, generation,
                   s->h[OFFSET], s->h[LENGTH]);
          }
#endif
          require_current(p->tls, "acceptance");
          // The callback and policy refresh run synchronously. A complete
          // reply can expire while both still have private scratch data.
          if (now() >= p->expires) {
            fprintf(stderr, "slot %u map %u offset %u expired before acceptance\n",
                    i, generation, s->h[OFFSET]);
            lost(q, i);
            return;
          }
          memcpy(output + s->h[OFFSET], p->reply + HEADER_WORDS + 1,
                 need - header);
          int error = checkpoint_save(s->h, output);
          if (error) {
            fprintf(stderr, "checkpoint write failed errno %d\n", error);
            abort_reply("checkpoint rejected", i, s);
          }
#if defined(CM5_NATIVE_RESTART_TEST) || defined(CM5_TEST_COORDINATOR_CUT)
          // The selected durable result is visible, but not yet credited.
          const char *cut = getenv("CM5_KILL_AFTER_SAVE");
          char marker[32];
          snprintf(marker, sizeof(marker), "%u/%u", generation, q->done + 1);
          if (cut && !strcmp(cut, marker)) {
#ifdef CM5_CRASH
            printf("CM5_CRASH saved %s\n", marker);
            CHECK(!fflush(stdout));
            raise(SIGSTOP);
            abort();
#else
            raise(SIGKILL);
#endif
          }
#endif
#ifdef CM5_ARM_ROTATE
          if (rotate) {
            CHECK(latest.number == 17);
            printf("CM5_REFRESH accepted %u %u %u %u 17\n", i, generation,
                   s->h[OFFSET], s->h[LENGTH]);
          }
#endif
#ifdef CM5_POOL_TEST
          if (generation == 5 && q->done == 2 &&
              getenv("CM5_CRASH_COORDINATOR"))
            raise(SIGKILL);
#endif
        }
#if defined(CM5_SIX) && defined(CM5_ARM_VULKAN) && defined(CM5_POOL_TEST)
        // Retirement clears the length and can change the attempt.
        uint32_t length = s->h[LENGTH], attempt = s->h[ATTEMPT];
#endif
        CHECK(retire_tile(q, s, !status));
#if defined(CM5_SIX) && defined(CM5_ARM_VULKAN) && defined(CM5_POOL_TEST)
        if (status == TILE_LATE || (attempt && !status))
          printf("CM5_RETIRE %s %u %u %u %u %u\n",
                 status ? "expired" : "credited", i, generation, s->h[OFFSET],
                 length, attempt);
#endif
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
#ifdef CM5_SILENT
  if (i == 1) {
    int64_t elapsed = now() - (p->expires - DEADLINE);
    CHECK(elapsed >= DEADLINE);
    fprintf(stderr, "CM5_READ_TIMEOUT %u %u %u %lld ms\n", i, generation,
            s->h[OFFSET], (long long)elapsed);
  }
#endif
  fprintf(stderr, "discarded %zu partial bytes at %u completed tiles\n",
          p->used, q->done);
  lost(q, i);
}
void pool_map(enum pool_stage stage, const uint32_t *input, uint32_t *output,
              uint32_t count) {
  CHECK(pool_buffers_valid(input, output, count));
  CHECK(stage == CPU_ONLY || (stage == CPU_THEN_COMPUTE && shader_bytes));
  if (generation)
    join_workers(false);
  CHECK(++generation);
#ifdef CM5_WORKLOAD_LIMITS
  struct pool_profile expected = pool_profile(generation);
  CHECK(expected.count == count && expected.stage == stage &&
        expected.has_input == (input != NULL) &&
        (!input || pool_input_valid(generation, 0, input, count)));
#endif
  if (synchronized_policy())
    distribute_list();
  struct work_queue q;
  partition(&q, generation, count);
  // Keep both cached and newly computed tiles private until publication.
  size_t bytes = count * sizeof(*output);
  uint32_t *staged = malloc(bytes);
  CHECK(staged);
  if (!checkpoint_restore(&q, stage, count, input, staged, &policy,
                          sizeof(policy), authorize_restore)) {
    free(staged);
    notify_incomplete_roster(NULL);
    exit(2);
  }
  bool restored = q.done != 0;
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
      if (assign_tile(&q, s))
        request(p, s, stage, input);
      live++;
      eligible += !s->offline;
      if (!s->h[LENGTH])
        continue;
      fds[i].fd = SSL_get_fd(p->tls);
      fds[i].events = p->events;
      busy++;
      if (deadline(p) < limit)
        limit = deadline(p);
    }
    CHECK(live >= POOL_NODES - 1 && eligible);
    CHECK(busy);
    int64_t left = limit - now();
    int rc = poll(fds, POOL_NODES, left > 0 ? left : 0);
    if (rc < 0 && errno == EINTR)
      continue;
    CHECK(rc >= 0);
    for (unsigned i = 0; i < POOL_NODES; i++) {
      struct peer *p = &peers[i];
      if (fds[i].fd < 0 || (!fds[i].revents && now() < deadline(p)))
        continue;
      if (p->write_until && !transmit(p, input)) {
        fprintf(stderr, "request failed slot %u map %u at %u completed tiles\n",
                i, generation, q.done);
        lost(&q, i);
      } else if (!p->write_until)
        progress(&q, i, input, staged);
    }
#ifdef CM5_POOL_TEST
    if (generation == 5 && peers[1].tls && peers[1].write_until && q.done == 23)
      fprintf(stderr, "sending at 23 completed tiles\n");
#endif
#ifdef CM5_BOARD_LOSS
    // Synchronize the external power cut with actual coordinator state.
    const struct slot *victim = &q.slots[2];
    bool cut = stage == CPU_THEN_COMPUTE || generation == 5;
    if (!reported && cut && q.done + 1 == q.tiles && victim->h[LENGTH] &&
        peers[2].used == (HEADER_WORDS + 1) * 4 + victim->h[LENGTH] * 2) {
      printf("CM5_PENDING 2 %u %u %zu %u\n", generation, victim->h[OFFSET],
             peers[2].used, q.done);
      reported = true;
    }
#endif
  }
#ifdef CM5_POOL_TEST
  const char *stop = getenv("CM5_STOP_MAP");
  if (stop && generation == strtoul(stop, NULL, 10)) {
    fprintf(stderr, "paused before map publication %u tiles %u\n", generation,
            q.done);
    raise(SIGSTOP);
  }
#endif
#ifdef CM5_ARM_PUBLISH
  // Only the lab coordinator receives the second signed list.
  if (generation == 2) {
    CHECK(!restored && latest.number == 16 && q.done == 24 && q.tail == q.tiles);
    printf("CM5_STAGED %u %u", generation, q.done);
    for (unsigned i = 0; i < POOL_NODES; ++i)
      printf(" %u", q.slots[i].completed);
    puts("");
    CHECK(!rename("/keys/next.der", crl_path));
  }
#endif
  authorize_results("publication", restored ? NULL : &q);
#ifdef CM5_ARM_PUBLISH
  if (generation == 2) {
    CHECK(latest.number == 17);
    puts("CM5_PUBLISH allowed 17");
  }
#endif
  memcpy(output, staged, bytes);
  free(staged);
  printf("{\"map\":%u,\"tiles\":%u,\"retries\":%u,\"completed\":[", generation,
         q.tiles, q.tail - q.tiles);
  for (int i = 0; i < POOL_NODES; i++)
    printf("%s%u", i ? "," : "", q.slots[i].completed);
  puts("]}");
}

#ifdef CM5_GATEWAY
#include "gateway.h"
#endif

// One authenticated stream can skip maps, e.g. after checkpoint restore.
// Track the current map only. A failed tile retries on a different worker.
struct assignments {
  uint32_t map, stage, input, count;
  struct {
    uint32_t start, end;
  } ranges[POOL_TILES];
};

static const char *admit_request(struct assignments *a, const uint32_t *msg) {
  uint32_t map = msg[MAP], start = msg[OFFSET], n = msg[LENGTH];
  uint32_t stage = msg[HEADER_WORDS], input = msg[HEADER_WORDS + 1];
  if (!map)
    return start || n || msg[ATTEMPT] || stage || input ? "finish" : NULL;
  if (map < a->map)
    return "stale";
  if (n < POOL_CORES || n > POOL_MAX_CHUNK ||
      start > POOL_MAX_CHUNK * POOL_NODES - n || msg[ATTEMPT] > 1)
    return "bounds";
#ifdef CM5_WORKLOAD_LIMITS
  struct pool_profile expected = pool_profile(map);
  if (!expected.count || stage != expected.stage || input != expected.has_input)
    return "workload profile";
  // Use the same partition as the coordinator, including uneven tails.
  // The attempt bit can change on reassignment, the range cannot.
  struct work_queue canonical;
  partition(&canonical, map, expected.count);
  unsigned i = 0;
  while (i < canonical.tiles && canonical.tasks[i][OFFSET] != start)
    ++i;
  if (i == canonical.tiles || canonical.tasks[i][LENGTH] != n)
    return "workload range";
#endif
  if (input > 1 ||
      (stage != CPU_ONLY && (stage != CPU_THEN_COMPUTE || !shader_bytes)))
    return "profile";
#ifdef CM5_GATEWAY
  if (!input || stage != CPU_ONLY)
    return "profile";
  if (map > AOS_LINK_MAPS || n > AOS_LINK_WORDS || start > AOS_LINK_POINTS - n)
    return "board bounds";
#endif
  if (map != a->map) {
    a->map = map;
    a->stage = stage;
    a->input = input;
    a->count = 0;
  } else if (stage != a->stage || input != a->input)
    return "profile";
  if (a->count == POOL_TILES)
    return "limit";
  for (unsigned i = 0; i < a->count; ++i)
    if (start < a->ranges[i].end && a->ranges[i].start < start + n)
      return "overlap";
  a->ranges[a->count].start = start;
  a->ranges[a->count++].end = start + n;
  return NULL;
}

// v4 binds the final command to this TLS stream, slot, map and a fresh
// challenge. Keep the request the same size as the other control frames.
enum { FINISH_TAG = 0x454e4434, FINISHED_TAG = 0x41434b34 };
struct finish_frame {
  uint32_t map_zero, tag, last, slot, challenge[2];
};
_Static_assert(sizeof(struct finish_frame) == (HEADER_WORDS + 2) * 4,
               "finish control layout");

// Drive all nonblocking links under one deadline. A stalled first slot
// must not prevent sending to or collecting replies from other slots.
static unsigned finish_workers(void) {
  struct pollfd fds[POOL_NODES];
  struct finish_frame expected[POOL_NODES], reply[POOL_NODES];
  size_t used[POOL_NODES] = {0};
  bool reading[POOL_NODES] = {0};
  int64_t until = now() + DEADLINE;
  unsigned confirmed = 0;
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    SSL *s = peers[i].tls;
    expected[i] = (struct finish_frame){.tag = FINISH_TAG, .last = generation,
                                        .slot = i};
    CHECK(RAND_bytes((unsigned char *)expected[i].challenge,
                     sizeof(expected[i].challenge)) == 1);
    fds[i] = (struct pollfd){.fd = s ? SSL_get_fd(s) : -1, .events = POLLOUT};
  }
  for (;;) {
    bool active = false, buffered = false;
    for (unsigned i = 0; i < POOL_NODES; ++i) {
      if (fds[i].fd < 0)
        continue;
      active = true;
      if (reading[i] && SSL_pending(peers[i].tls))
        buffered = true;
    }
    int64_t left = until - now();
    if (!active || left <= 0)
      break;
    int n = poll(fds, POOL_NODES, buffered ? 0 : (int)left);
    if (n < 0 && errno == EINTR)
      continue;
    if (n < 0)
      break;
    for (unsigned i = 0; i < POOL_NODES; ++i) {
      SSL *s = peers[i].tls;
      if (fds[i].fd < 0 || (!fds[i].revents && !(reading[i] && SSL_pending(s))))
        continue;
      if ((!reading[i] && check_session(s) != SESSION_VALID) || now() >= until) {
        fds[i].fd = -1;
        continue;
      }
      unsigned char *data = (unsigned char *)(reading[i] ? &reply[i] : &expected[i]);
      int bytes = sizeof(expected[i]) - used[i];
      ERR_clear_error();
      int rc = reading[i] ? SSL_read(s, data + used[i], bytes)
                          : SSL_write(s, data + used[i], bytes);
      if (rc <= 0) {
        int err = SSL_get_error(s, rc);
        if (err == SSL_ERROR_WANT_READ || err == SSL_ERROR_WANT_WRITE)
          fds[i].events = err == SSL_ERROR_WANT_READ ? POLLIN : POLLOUT;
        else
          fds[i].fd = -1;
        continue;
      }
      used[i] += rc;
      if (used[i] == sizeof(expected[i])) {
        if (reading[i]) {
          if (!memcmp(&reply[i], &expected[i], sizeof(reply[i])) &&
              !SSL_pending(s) && check_session(s) == SESSION_VALID && now() < until)
            confirmed |= 1u << i;
          fds[i].fd = -1;
          continue;
        }
        reading[i] = true;
        expected[i].tag = FINISHED_TAG;
        used[i] = 0;
      }
      fds[i].events = reading[i] ? POLLIN : POLLOUT;
    }
  }
  return confirmed;
}

static int worker(int fd, struct sockaddr_in *addr) {
  int64_t until = now() + HELLO_MS;
#ifdef CM5_POOL_TEST
  const char *join_fault = getenv("CM5_SUPERVISOR_FAULT");
  bool stop_input = join_fault && !strcmp(join_fault, "blocked-send");
  if (stop_input) {
    int size = 2048;
    CHECK(!setsockopt(fd, SOL_SOCKET, SO_RCVBUF, &size, sizeof(size)));
  }
#endif
  int rc = connect(fd, (struct sockaddr *)addr, sizeof(*addr));
  if (rc < 0) {
    CHECK(errno == EINPROGRESS && await(fd, POLLOUT, until));
    int err;
    socklen_t len = sizeof(err);
    CHECK(!getsockopt(fd, SOL_SOCKET, SO_ERROR, &err, &len) && !err);
  }
  SSL *s = SSL_new(context);
  CHECK(s && SSL_set_fd(s, fd));
  CHECK(handshake(s, until));
  size_t sent = 0;
#ifdef CM5_POOL_TEST
  if (join_fault && !strcmp(join_fault, "extra-hello")) {
    unsigned char frame[sizeof(identity) + 1] = {0};
    memcpy(frame, &identity, sizeof(identity));
    CHECK(transfer(s, frame, sizeof(frame), true, until));
    sent = sizeof(identity);
  }
  if (join_fault && (!strcmp(join_fault, "partial-hello") ||
                     !strcmp(join_fault, "split-hello"))) {
    sent = sizeof(identity) - 1;
    CHECK(transfer(s, &identity, sent, true, until));
  }
  if (join_fault && !strcmp(join_fault, "partial-hello")) {
    raise(SIGSTOP);
    CHECK(await(fd, POLLIN, now() + 1000));
    uint32_t unexpected;
    ERR_clear_error();
    int n = SSL_read(s, &unexpected, sizeof(unexpected));
    CHECK(n <= 0);
    int err = SSL_get_error(s, n);
    CHECK(err == SSL_ERROR_ZERO_RETURN || err == SSL_ERROR_SSL ||
          err == SSL_ERROR_SYSCALL);
    fprintf(stderr, "partial hello closed before welcome\n");
    drop(s);
    return 0;
  }
#endif
  CHECK(transfer(s, (unsigned char *)&identity + sent, sizeof(identity) - sent,
                 true, until));
  uint32_t welcome = 0;
  CHECK(transfer(s, &welcome, 4, false, until) && welcome == identity.version);
#ifdef CM5_BOUND_LAUNCH
  {
    unsigned char scope[LAUNCH_SCOPE_BYTES];
    CHECK(transfer(s, scope, sizeof(scope), false, until) &&
          !memcmp(scope, admission.scope, sizeof(scope)));
  }
#endif
  require_frame_end(s, "welcome");
#ifdef CM5_POOL_TEST
  if (join_fault && !strcmp(join_fault, "idle-input"))
    CHECK(transfer(s, &welcome, 1, true, until));
#endif
  uint32_t *input = malloc(POOL_MAX_CHUNK * 4);
  CHECK(input);
  struct assignments accepted = {0};
  uint32_t policy_map = 0;
  struct finish_frame finish = {0};
  for (;;) {
    uint32_t msg[HEADER_WORDS + 2];
    // A quiet worker may wait through other workers' assignments. Once
    // we read a command byte, charge the header and payload to the same
    // local deadline as execution. TLS record boundaries cannot renew it.
    if (!transfer(s, msg, 1, false, now() + 120000)) {
      fprintf(stderr, "worker %u lost request stream after map %u\n",
              identity.slot, generation);
      free(input);
      drop(s);
      return 2;
    }
    until = now() + DEADLINE;
    if (!transfer(s, (unsigned char *)msg + 1, sizeof(msg) - 1, false, until)) {
      fprintf(stderr, "worker %u lost request header after map %u\n",
              identity.slot, generation);
      free(input);
      drop(s);
      return 2;
    }
    if (synchronized_policy()) {
      if (!msg[MAP] && msg[OFFSET] == LIST_TAG) {
        receive_list(s, msg, &policy_map, until);
        continue;
      }
      CHECK(!msg[MAP] || msg[MAP] == policy_map);
      if (!msg[MAP] && identity.version == FINISH_VERSION) {
        memcpy(&finish, msg, sizeof(finish));
        CHECK(policy_map && finish.tag == FINISH_TAG &&
              finish.last == policy_map && finish.slot == identity.slot);
        // The common reader checks a canonical empty finish header.
        memset(msg, 0, sizeof(msg));
      }
#ifdef CM5_GATEWAY
      // Even a finish frame would access the board.
      CHECK(!coordinator_pin || policy_map);
#endif
    }
    const char *reason = admit_request(&accepted, msg);
    if (reason) {
      fprintf(stderr, "rejected request %s\n", reason);
      free(input);
      drop(s);
      return 2;
    }
    if (!msg[MAP]) {
      require_frame_end(s, "request");
#ifdef CM5_FINISH_PROBE
      if (!identity.slot && !getenv("CM5_STOP_END") && !getenv("CM5_STOP_ACK")) {
        fprintf(stderr, "gateway paused before finish after map %u\n", policy_map);
        raise(SIGSTOP);
      }
#endif
#ifdef CM5_POOL_TEST
      if (join_fault && !strcmp(join_fault, "pause-finish")) {
        fprintf(stderr, "paused before finish after map %u\n", policy_map);
        raise(SIGSTOP);
      }
#endif
      // An idle TLS stream can outlive its grant. A finish frame can
      // issue a board command even though no tile or reply follows.
      require_current(s, "finish");
      CHECK(now() < until);
#ifdef CM5_POOL_TEST
      if (join_fault && !strcmp(join_fault, "pause-finish"))
        fprintf(stderr, "accepted finish after map %u\n", policy_map);
#endif
      break;
    }
    const unsigned n = msg[LENGTH], has_input = msg[HEADER_WORDS + 1];
#ifndef CM5_GATEWAY
    const unsigned stage = msg[HEADER_WORDS];
#endif
#ifdef CM5_REJOIN
    bool replacement = identity.slot == 1 && !generation &&
                       !getenv("CM5_SUPERVISOR_FAULT");
#endif
    generation = msg[MAP];
#ifdef CM5_POOL_TEST
    if (stop_input && generation == 5) {
      CHECK(has_input && msg[OFFSET] == 8193);
      fprintf(stderr, "stopped before payload\n");
      raise(SIGSTOP);
    }
#endif
    if (has_input && !transfer(s, input, n * 4, false, until)) {
      fprintf(stderr, "worker %u lost request payload for map %u\n",
              identity.slot, generation);
      free(input);
      drop(s);
      return 2;
    }
    require_frame_end(s, "request");
#ifdef CM5_WORKLOAD_LIMITS
    if (has_input && !pool_input_valid(generation, msg[OFFSET], input, n)) {
      fprintf(stderr, "rejected request workload input\n");
      free(input);
      drop(s);
      return 2;
    }
#endif
#ifdef CM5_POOL_TEST
    if (join_fault && !strcmp(join_fault, "paused-expiry") && generation == 1)
      raise(SIGSTOP);
    pause_after_leaf = join_fault && !strcmp(join_fault, "crl-expiry") &&
                       generation == 1;
#endif
#ifdef CM5_REJOIN
    if (replacement) {
      CHECK(generation == 6 && msg[OFFSET] == 1366 && !msg[ATTEMPT]);
      puts("CM5_REJOIN dispatch 6 1366 0");
      CHECK(!raise(SIGSTOP));
    }
#endif
    require_current(s, "execution");
    if (now() >= until) {
      fprintf(stderr, "slot %u map %u offset %u expired before execution\n",
              identity.slot, generation, msg[OFFSET]);
      free(input);
      drop(s);
      return 2;
    }
#ifdef CM5_POOL_TEST
    if (join_fault && !strcmp(join_fault, "paused-expiry") && generation == 1)
      fprintf(stderr, "starting stopped tile\n");
#endif
#ifdef CM5_GATEWAY
    board_tile(msg, input, s, until);
    msg[HEADER_WORDS] = 0;
    CHECK(transfer(s, msg, (HEADER_WORDS + 1) * 4, true, until));
    CHECK(transfer(s, input, n * 4, true, until));
#else
#ifdef CM5_TEST_DEVICE_LOSS
    bool lose = identity.slot == 2 && generation == 2 && msg[OFFSET] == 16384;
    if (lose) {
      CHECK(!setenv("VK_DRIVER_FILES", "/absent-test-icd.json", 1));
      fprintf(stderr, "slot 2 disabled ICD for offset 16384\n");
    }
#endif
    struct child c = start_tile_until(msg, stage, has_input ? input : NULL,
                                      identity.mode, shader, shader_bytes, until);
    msg[HEADER_WORDS] = collect_tile(c, 0);
#ifdef CM5_TEST_DEVICE_LOSS
    if (lose) {
      CHECK(msg[HEADER_WORDS] == 1 &&
            !setenv("VK_DRIVER_FILES", "/lvp_icd.json", 1));
      fprintf(stderr, "slot 2 restored ICD before refusal\n");
    }
#endif
#ifdef CM5_BOARD_LOSS
    if (msg[ATTEMPT] && !msg[HEADER_WORDS])
      printf("CM5_RETRY %u %u %u %u\n", identity.slot, generation, msg[OFFSET],
             n);
#endif
#ifdef CM5_POOL_TEST
    const char *fault = getenv("CM5_SUPERVISOR_FAULT");
    if (fault && !strcmp(fault, "crl-expiry"))
      fprintf(stderr, "executed expired tile status %u\n", msg[HEADER_WORDS]);
    if (fault && !strcmp(fault, "wrong-field") && generation == 2) {
      CHECK(stage == CPU_THEN_COMPUTE && !msg[HEADER_WORDS] && n);
      c.page->data[n - 1] ^= 1;
      printf("CM5_DAMAGE %u %u %u %u %u\n", identity.slot, generation,
             msg[OFFSET], n, msg[ATTEMPT]);
    }
    if (fault && ((!strcmp(fault, "wrong-cpu") && generation == 1) ||
                  (!strcmp(fault, "wrong-generated") && generation == 3) ||
                  (!strcmp(fault, "wrong-compute") && generation == 5))) {
      CHECK(!msg[HEADER_WORDS]);
      c.page->data[n - 1] ^= 1;
    }
    if (fault && generation == 1 &&
        (!strcmp(fault, "long-result") || !strcmp(fault, "long-retry"))) {
      CHECK(n == 4 && !msg[HEADER_WORDS]);
      uint32_t frame[HEADER_WORDS + 6] = {0};
      bool retry = !strcmp(fault, "long-retry");
      if (retry)
        msg[HEADER_WORDS] = TILE_LATE;
      memcpy(frame, msg, (HEADER_WORDS + 1) * 4);
      if (!retry)
        memcpy(frame + HEADER_WORDS + 1, c.page->data, n * 4);
      CHECK(transfer(s, frame, (HEADER_WORDS + 1 + (retry ? 0 : n)) * 4 + 1,
                     true, until));
      munmap(c.page, sizeof(*c.page));
      continue;
    }
    if (fault && generation == 5 && !strcmp(fault, "stale"))
      --msg[MAP];
    if (fault && generation == 6 && !strcmp(fault, "stale-rejoin")) {
      CHECK(!msg[HEADER_WORDS] && identity.slot == 1 && !msg[ATTEMPT] &&
            msg[OFFSET] == 8193);
      --msg[MAP];
      fprintf(stderr, "replacement replies as map %u\n", msg[MAP]);
    }
    if (fault && generation == 5 && !strcmp(fault, "bad-status"))
      msg[HEADER_WORDS] = TILE_LATE + 1;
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
#ifdef CM5_SILENT
      // Withhold the suffix until the coordinator retires the stream.
      // A new dispatch, socket error or local timeout fails the fixture.
      struct pollfd fd = {.fd = SSL_get_fd(s), .events = POLLIN};
      int64_t start = now();
      unsigned char byte;
      CHECK(!SSL_has_pending(s) && poll(&fd, 1, DEADLINE + 15000) == 1);
      CHECK(recv(fd.fd, &byte, 1, MSG_PEEK) == 0);
      printf("CM5_SILENT_EOF %u %u %u %lld ms\n", identity.slot, generation,
             msg[OFFSET], (long long)(now() - start));
#ifdef CM5_REJOIN
      CHECK(identity.slot == 1 && generation == 5 && msg[OFFSET] == 1366 &&
            n == 1366 && !raise(SIGSTOP));
      // Deliberately violate the old deadline on this retired stream only.
      // Local success does not mean that the coordinator received anything.
      ERR_clear_error();
      int written = SSL_write(s, (unsigned char *)c.page->data + n * 2, n * 2);
      printf("CM5_REJOIN old-suffix %u local-write %d\n", n * 2, written);
#endif
      munmap(c.page, sizeof(*c.page));
      free(input);
      drop(s);
      return 0;
#else
      if (pause_compute || !strcmp(fault, "pause"))
        raise(SIGSTOP);
      raise(SIGKILL);
#endif
    }
#endif
    if (!msg[HEADER_WORDS])
      CHECK(transfer(s, c.page->data, n * 4, true, until));
    munmap(c.page, sizeof(*c.page));
    // A hard compute rejection ends this worker's admission even if the
    // coordinator keeps sending valid, nonoverlapping assignments.
    if (msg[HEADER_WORDS] == 1) {
      fprintf(stderr, "worker %u retired after rejection map %u offset %u\n",
              identity.slot, generation, msg[OFFSET]);
      (void)SSL_shutdown(s);
      free(input);
      drop(s);
      return 2;
    }
#endif
  }
#ifdef CM5_GATEWAY
  bool finished = board_finish(s, until);
#else
  bool finished = true;
#endif
  if (identity.version == FINISH_VERSION && finished) {
    finish.tag = FINISHED_TAG;
#ifdef CM5_FINISH_PROBE
    if (!identity.slot && getenv("CM5_STOP_ACK")) {
      fprintf(stderr, "gateway paused after board completion\n");
      raise(SIGSTOP);
    }
#endif
#ifdef CM5_POOL_TEST
    if (join_fault && !strcmp(join_fault, "stall-finish")) {
      CHECK(transfer(s, &finish, sizeof(finish) / 2, true, now() + SEND_MS));
      fprintf(stderr, "paused after partial finish receipt\n");
      raise(SIGSTOP);
      exit(2);
    }
    if (join_fault && !strcmp(join_fault, "damage-finish")) {
      switch (identity.slot) {
      case 0: finish.tag = FINISH_TAG; break;
      case 1: --finish.last; break;
      case 2: ++finish.slot; break;
      case 3: finish.challenge[0] ^= 1; break;
      case 4: ++finish.map_zero; break;
      default: {
        unsigned char extra[sizeof(finish) + 1] = {0};
        memcpy(extra, &finish, sizeof(finish));
        CHECK(transfer(s, extra, sizeof(extra), true, now() + SEND_MS));
        drop(s);
        free(input);
        return 0;
      }
      }
    }
#endif
    int64_t send_until = now() + SEND_MS;
    CHECK(transfer(s, &finish, sizeof(finish), true,
                   until < send_until ? until : send_until));
  }
  free(input);
  drop(s);
  return 0;
}

#ifdef CM5_POOL_TEST
#include "test_requests.h"
#endif

#ifdef CM5_TEST_FLEET_LIMITS
// Built only into the separate fixture coordinator. The guest workers
// are the ordinary fleet executables. Complete signed policy exchange
// before delivering one invalid frame per authenticated connection.
static int test_workload_limits(void) {
  generation = 1;
  distribute_list();
  if (shader_bytes) {
    ++generation;
    distribute_list();
  }
  struct pool_profile spec = pool_profile(generation);
  struct work_queue q;
  partition(&q, generation, spec.count);
  uint32_t n = q.tasks[0][LENGTH];
  uint32_t after = shader_bytes ? 3 : 7;
  uint32_t frames[POOL_NODES][HEADER_WORDS + 2] = {
      {0, LIST_TAG, 1, after, 0, 0},
      {generation, 1, n, 0, spec.stage, 1},
      {generation, 0, n - 1, 1, spec.stage, 1},
      {generation, 0, n, 0, spec.stage, 0},
      {generation, 0, n, 0, !spec.stage, 1},
      {generation, 0, n, 0, spec.stage, 1},
  };
  int64_t until = now() + DEADLINE;
  for (unsigned i = 0; i < POOL_NODES; ++i)
    CHECK(transfer(peers[i].tls, frames[i], sizeof(frames[i]), true, until));
  uint32_t words[POOL_MAX_CHUNK];
  for (unsigned i = 0; i < n; ++i) {
    words[i] = shader_bytes ? 1 : 0;
    if (!shader_bytes)
      for (unsigned lane = 0; lane < 3; ++lane) {
        unsigned x = (i + spec.count - 1 + lane) % spec.count;
        words[i] |= ((73 * x + x / 11) % 251) << (8 * lane);
      }
  }
  CHECK(pool_input_valid(generation, 0, words, n));
  words[n - 1] ^= shader_bytes ? 1u : (1u << 16);
  CHECK(!pool_input_valid(generation, 0, words, n));
  printf("CM5_LIMIT mutated word %u value %u\n", n - 1, words[n - 1]);
  CHECK(transfer(peers[5].tls, words, n * sizeof(*words), true, until));
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    unsigned char byte;
    CHECK(!transfer(peers[i].tls, &byte, 1, false, until) && now() < until);
    printf("CM5_LIMIT denied %u\n", i);
  }
  return 2;
}
#endif

#if defined(CM5_PINNED_V4) && (!defined(CM5_GATEWAY) || !defined(CM5_BOUND_LAUNCH) || defined(CM5_NATIVE_RESTART_TEST))
#error Pinned v4 requires the bound native gateway without restart injection
#endif
#ifdef CM5_BOUND_LAUNCH
#if defined(CM5_GATEWAY) && (!defined(CM5_AUTH) || !defined(CM5_ETHERNET))
#error Native quorum requires authenticated Ethernet
#endif
static bool configured(const char *name) {
  const char *value = getenv(name);
  return value && *value;
}

// An empty environment must never turn a quorum launch into a board probe.
static void require_launch(bool server) {
  bool role = server ? configured("CM5_PERMIT_DIR") &&
                           configured("CM5_CHECKPOINT") &&
                           configured("CM5_CHECKPOINT_JOB") &&
                           !getenv("CM5_WORKER_PERMIT_DIR")
                     : configured("CM5_WORKER_PERMIT_DIR");
  if (!role || !configured("CM5_CRL") || !configured("CM5_CRL_SYNC") ||
      !configured("CM5_CRL_STATE")) {
    fprintf(stderr, "native quorum launch configuration required\n");
    exit(2);
  }
#ifdef CM5_PINNED_V4
  if (!configured("CM5_FINISH_ACK") || strcmp(getenv("CM5_FINISH_ACK"), "1") ||
      strcmp(getenv("CM5_CRL_SYNC"), "1")) {
    fprintf(stderr, "pinned v4 launch required\n");
    exit(2);
  }
#endif
}
#endif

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
#if defined(CM5_GATEWAY) || defined(CM5_BOUND_LAUNCH)
  CHECK(!getenv("CM5_CHECKPOINT_SCOPE"));
#else
  CHECK(server || !getenv("CM5_CHECKPOINT_SCOPE"));
#endif
  CHECK(server ? argc == 7 : argc == 8 && !strcmp(argv[1], "worker"));
#ifdef CM5_BOUND_LAUNCH
  require_launch(server);
#elif defined(CM5_GATEWAY_DIAGNOSTIC)
  CHECK(!getenv("CM5_PERMIT_DIR") && !getenv("CM5_WORKER_PERMIT_DIR") &&
        !getenv("CM5_CRL_STATE"));
#endif
  signal(SIGPIPE, SIG_IGN);
  // Treat a file size limit like other storage failures so that waiting
  // workers receive an abort before the coordinator exits.
  if (server && getenv("CM5_CHECKPOINT"))
    CHECK(signal(SIGXFSZ, SIG_IGN) != SIG_ERR);
  setvbuf(stdout, NULL, _IOLBF, 0);
  setup(argv[4], argv[5], argv[6]);
  // The coordinator validates its independent revision directory in
  // checkpoint_open. Only workers restore a pair of signed DER files.
  if (!server)
    CHECK(!getenv("CM5_CHECKPOINT") && !getenv("CM5_CHECKPOINT_JOB") &&
          !getenv("CM5_PERMIT_DIR"));
  const char *state = server ? NULL : getenv("CM5_CRL_STATE");
  const char *worker_permit = getenv("CM5_WORKER_PERMIT_DIR");
  CHECK(!worker_permit || state);
  unsigned char leaf[32];
  if (state) {
    CHECK(fingerprint(SSL_CTX_get0_certificate(context), leaf));
    claim_worker(leaf);
  }
  if (state && (!synchronized_policy() ||
                !policy_restore(state, SSL_CTX_get_cert_store(context),
                                SSL_CTX_get0_certificate(context)))) {
    fprintf(stderr, "worker policy state rejected before startup\n");
    exit(2);
  }
  if (state)
    printf("CM5_STATE restored local %llu received %llu\n",
           (unsigned long long)latest.number,
           (unsigned long long)received_revision.number);
  if (!revocation_allowed(SSL_CTX_get_cert_store(context),
                          SSL_CTX_get0_certificate(context), NULL)) {
    // At startup only an authenticated local withdrawal can set latest
    // on denial. Lock and advance an existing matching job before exit.
    // Never enroll a new roster or open a listener on this path.
    if (server && latest.number && getenv("CM5_CHECKPOINT")) {
      CHECK(fingerprint(SSL_CTX_get0_certificate(context),
                        policy.roster.coordinator));
      checkpoint_open(getenv("CM5_CHECKPOINT"), &policy.roster, &latest);
    }
    fprintf(stderr, "revocation policy denied before startup\n");
    exit(2);
  }
#ifdef CM5_ARM_CRL
  printf("CM5_CRL_ACCEPTED %llu\n", (unsigned long long)latest.number);
#endif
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
    CHECK(fingerprint(SSL_CTX_get0_certificate(context),
                      policy.roster.coordinator));
    CHECK(atexit(release_members) == 0);
    restored_roster = checkpoint_open(getenv("CM5_CHECKPOINT"), &policy.roster,
                                      crl_path ? &latest : NULL);
    checkpoint_start(restored_roster);
#ifdef CM5_BOUND_LAUNCH
    CHECK(bind_scope());
#endif
    listener = fd;
    CHECK(!bind(fd, (struct sockaddr *)&addr, sizeof(addr)) && !listen(fd, 16));
    socklen_t len = sizeof(addr);
    CHECK(!getsockname(fd, (struct sockaddr *)&addr, &len));
    printf("{\"port\":%u}\n", ntohs(addr.sin_port));
    join_workers(true);
    if (!restored_roster && !checkpoint_enroll(&policy.roster))
      abort_pool_session();
    if (getenv("CM5_CHECKPOINT")) {
      char id[JOB_TEXT_SIZE];
      checkpoint_id(id, &policy.roster);
#if defined(CM5_MIXED_RESUME) && !defined(CM5_COLD)
      // PID 1 keeps the original selector outside the recovery directory.
      if (!restored_roster) {
        FILE *selector = fopen("/selector", "wx");
        CHECK(selector && fputs(id, selector) >= 0 && !fclose(selector));
      }
#endif
      printf("{\"checkpoint_job\":\"%s\"}\n", id);
    }
#ifdef CM5_POOL_TEST
    const char *scenario = getenv("CM5_INVALID_REQUESTS");
    if (scenario) {
      rc = test_requests(scenario);
      close(fd);
      SSL_CTX_free(context);
      return rc;
    }
#endif
#ifdef CM5_TEST_FLEET_LIMITS
    return test_workload_limits();
#endif
    rc = pool_main();
    if (identity.version == FINISH_VERSION) {
#ifdef CM5_NATIVE_RESTART_TEST
      // Let the recovery lab remove one real guest after both maps verify
      // but before any fresh finish challenge leaves the coordinator.
      if (getenv("CM5_STOP_BEFORE_FINISH")) {
        CHECK(restored_roster && !rc);
        puts("CM5_BEFORE_FINISH");
        raise(SIGSTOP);
      }
#endif
      unsigned confirmed = finish_workers();
      unsigned missing = ((1u << POOL_NODES) - 1) ^ confirmed;
      for (unsigned i = 0; i < POOL_NODES; ++i)
        if (peers[i].tls)
          drop_peer(i);
      close(fd);
      printf("{\"backend\":\"%s\",\"maps\":%u,\"status\":%d,"
             "\"finish_confirmed\":%u,\"finish_unconfirmed\":%u}\n",
             argv[5], generation, rc, confirmed, missing);
      SSL_CTX_free(context);
      return rc ? rc : missing ? 3 : 0;
    }
    uint32_t finish[HEADER_WORDS + 2] = {0};
    for (int i = 0; i < POOL_NODES; i++)
      if (peers[i].tls) {
#if defined(CM5_GATEWAY) && defined(CM5_AUTH) && !defined(CM5_PINNED_V4)
        // Signed QEMU fixture only. Send headers without payloads so any
        // worker that starts reading data fails the rejection test.
        if (getenv("CM5_TEST_HEADERS")) {
          const uint32_t bad[][HEADER_WORDS + 2] = {
              {6, 0, 96, 1, CPU_ONLY, 1}, {6, 95, 4, 0, CPU_ONLY, 1},
              {6, 0, 97, 0, CPU_ONLY, 1}, {6, 2300, 4, 0, CPU_ONLY, 1},
              {7, 0, 4, 0, CPU_ONLY, 1},  {0, 0, 0, 0, 0, 1},
          };
          memcpy(finish, bad[i], sizeof(finish));
          CHECK(transfer(peers[i].tls, finish, sizeof(finish), true,
                         now() + 1000));
          unsigned char byte;
          int64_t until = now() + 5000;
          CHECK(!transfer(peers[i].tls, &byte, 1, false, until) &&
                now() < until);
          printf("header rejected slot %d\n", i);
        } else
#endif
          transfer(peers[i].tls, finish, sizeof(finish), true, now() + 1000);
        drop_peer(i);
#ifdef CM5_POOL_TEST
        if (!i && getenv("CM5_STOP_BETWEEN_FINISH")) {
          CHECK(!peers[i].tls);
          fprintf(stderr, "paused after releasing slot zero\n");
          raise(SIGSTOP);
        }
#endif
      }
    close(fd);
    printf("{\"backend\":\"%s\",\"maps\":%u,\"status\":%d}\n", argv[5],
           generation, rc);
  } else {
    identity.slot = number(argv[7], POOL_NODES - 1);
    if (state) {
      coordinator_pin = worker_start(policy_dir, worker_permit, leaf, &latest,
                                     &received_revision);
      if (coordinator_pin)
        SSL_CTX_set_verify(context, SSL_CTX_get_verify_mode(context),
                           verify_coordinator);
    }
#ifdef CM5_BOUND_LAUNCH
    CHECK(coordinator_pin && bind_scope());
#endif
#ifdef CM5_GATEWAY_DIAGNOSTIC
    board_start(now() + DEADLINE);
#elif !defined(CM5_GATEWAY) && !defined(CM5_FLEET_SCOPE)
    CHECK(worker_ready(identity.mode, shader, shader_bytes));
#endif
    rc = worker(fd, &addr);
  }
  SSL_CTX_free(context);
  return rc;
}
