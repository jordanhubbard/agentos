// SPDX-License-Identifier: BSD-2-Clause
// Host-only bridge for the private Arm virt qualification fixture.
#pragma once
#include "contracts/compute_link.h"
#include <errno.h>
#include <poll.h>
#include <stdbool.h>
#include <sys/un.h>

static FILE *board;
static int board_fd;
static int64_t board_until;
static unsigned sequence = 1;

// One board per gateway process. Limit each stdio refill, including those
// inside a single fgets/fread, to the original command's remaining time.
static ssize_t board_read(void *cookie, char *buf, size_t bytes) {
  (void)cookie;
  struct pollfd p = {board_fd, POLLIN, 0};
  for (;;) {
    int64_t left = board_until - now();
    CHECK(left > 0);
    int ready = poll(&p, 1, left);
    if (ready < 0 && errno == EINTR)
      continue;
    CHECK(ready > 0 && now() < board_until);
    ssize_t n = recv(board_fd, buf, bytes, MSG_DONTWAIT);
    if (n < 0 && (errno == EINTR || errno == EAGAIN || errno == EWOULDBLOCK))
      continue;
    return n;
  }
}

static void board_open(int fd, int64_t until) {
  board_fd = fd;
  board_until = until;
  board = fopencookie(NULL, "r", (cookie_io_functions_t){.read = board_read});
  CHECK(board);
}

// A partial frame is fatal. Never block or replay an ambiguous write.
static void board_write(const void *data, size_t bytes) {
  CHECK(now() < board_until);
  CHECK(send(board_fd, data, bytes, MSG_NOSIGNAL | MSG_DONTWAIT) ==
        (ssize_t)bytes);
}

/* Validate the entire tile before replacing even one private input word. */
static void accept_result(const struct aos_link_request *req,
                          const struct aos_link_response *rep, uint32_t *data) {
  CHECK(data && aos_link_output_valid(rep));
  if (!aos_link_stencil_matches(req, rep)) {
    fprintf(stderr, "rejected result %u %u %u %u\n", identity.slot,
            req->map, req->offset, req->count);
    exit(2);
  }
  for (unsigned i = 0; i < rep->count; i++)
    data[i] = rep->output[i];
}

#ifdef CM5_ETHERNET
#ifdef CM5_AUTH
#include "link_auth.h"
#endif
// QEMU stream netdev prefixes each frame with its big-endian length.
struct board_dispatch {
  SSL *session;
  int64_t until;
};
static void board_frame(const struct aos_link_request *req, int probe,
                        const struct board_dispatch *dispatch) {
#ifdef CM5_AUTH
  struct aos_signed_request packet = {
      AOS_SIGN_REQUEST, identity.slot, transport, *req, {0}};
  if (probe == 5)
    packet.slot = (identity.slot + 1) % 6;
  if (probe == 6)
    packet.domain = AOS_SIGN_RESPONSE;
  sign_frame(&packet, probe == 3);
  if (probe == 4)
    packet.body.input[0] ^= 1;
  // Retain the first signed workload packet, never a signing key.
  // On the next boot inject it at exactly the same transport number.
  if (transport == 3) {
#ifdef CM5_PINNED_V4
    char path[64];
    snprintf(path, sizeof(path), "first-%u.bin", identity.slot);
    FILE *f = fopen(path, "wbx");
    CHECK(f && fwrite(&packet, sizeof(packet), 1, f) == 1 && !fclose(f));
#else
    const char *previous = getenv("CM5_PRIOR_BOOT");
    CHECK(previous);
    char path[64];
    // Only the cross-boot probe reads another case's evidence.
    snprintf(path, sizeof(path), "%sfirst-%u.bin",
             probe == 7 ? "../normal/" : "", identity.slot);
    if (probe == 7) {
      FILE *f = fopen(path, "rb");
      CHECK(f && fread(&packet, sizeof(packet), 1, f) == 1 && !fclose(f));
    } else if (*previous == '0') {
      FILE *f = fopen(path, "wb");
      CHECK(f && fwrite(&packet, sizeof(packet), 1, f) == 1 && !fclose(f));
    }
#endif
  }
  const void *body = &packet;
  enum { bytes = sizeof(packet) };
#else
  const void *body = req;
  enum { bytes = sizeof(*req) };
#endif
  uint8_t wire[4 + sizeof(aos_to_board) + bytes];
  uint32_t size = sizeof(wire) - 4 - (probe == 2);
  uint32_t len = htonl(size);
  memcpy(wire, &len, 4);
  memcpy(wire + 4, aos_to_board, sizeof(aos_to_board));
  if (probe == 1)
    wire[4 + 11] ^= 1; // foreign source
  memcpy(wire + 4 + sizeof(aos_to_board), body, bytes);
#if defined(CM5_AUTH) && defined(CM5_NATIVE_RESTART_TEST)
  if (!identity.slot && dispatch && req->offset == AOS_LINK_RETIRE &&
      getenv("CM5_TEST_RETIRE_WITHDRAW") &&
      !strcmp(getenv("CM5_TEST_RETIRE_WITHDRAW"), "signed")) {
    fprintf(stderr, "gateway paused after signing RETIRE\n");
    raise(SIGSTOP);
  }
#endif
#ifdef CM5_FINISH_PROBE
  if (!identity.slot && !probe && !req->map && !req->count &&
      getenv("CM5_STOP_END")) {
    fprintf(stderr, "gateway paused after signing END\n");
    raise(SIGSTOP);
  }
#endif
#if defined(CM5_AUTH) && defined(CM5_GATEWAY_DIAGNOSTIC)
  if (!probe && req->map == 5 && getenv("CM5_PAUSE_SIGNED")) {
    fprintf(stderr, "paused signed tile %u %u %u\n", identity.slot, req->map,
            req->offset);
    raise(SIGSTOP);
  }
#endif
  // Signing, recording the first packet and replay probes can block.
  // Refresh the original caller's policy without renewing its deadline.
  if (dispatch) {
    require_current(dispatch->session, req->map ? "board dispatch"
                                                : "terminal dispatch");
    if (now() >= dispatch->until) {
      fprintf(stderr, "slot %u map %u offset %u expired before board dispatch\n",
              identity.slot, req->map, req->offset);
      exit(2);
    }
  }
  board_write(wire, size + 4);
}
static void exchange(const struct aos_link_request *req, unsigned status,
                     uint32_t *data, const struct board_dispatch *dispatch) {
  // Only intentional negative probes may bypass the final policy refresh.
  CHECK((status == AOS_LINK_REJECT) == (dispatch == NULL));
#if defined(CM5_AUTH) && !defined(CM5_PINNED_V4)
  if (transport == 3 && getenv("CM5_PRIOR_BOOT") &&
      !strcmp(getenv("CM5_PRIOR_BOOT"), "1"))
    board_frame(req, 7, NULL);
#endif
  board_frame(req, 0, dispatch);
  uint32_t len;
  uint8_t header[14];
  struct aos_link_response rep;
#ifdef CM5_AUTH
  struct aos_signed_response packet;
  CHECK(fread(&len, 4, 1, board) == 1 &&
        ntohl(len) == sizeof(header) + sizeof(packet));
  CHECK(fread(header, sizeof(header), 1, board) == 1 &&
        !memcmp(header, aos_from_nic, sizeof(header)));
  CHECK(fread(&packet, sizeof(packet), 1, board) == 1 &&
        trusted_reply(&packet));
  rep = packet.body;
  if (transport == 1) {
    packet.body.output[0] ^= 1;
    CHECK(!trusted_reply(&packet));
    puts("bad reply denied");
    board_frame(req, 0, NULL); // byte-identical replay, no response expected
  }
  transport++;
#else
  CHECK(fread(&len, 4, 1, board) == 1 &&
        ntohl(len) == sizeof(header) + sizeof(rep));
  CHECK(fread(header, sizeof(header), 1, board) == 1 &&
        !memcmp(header, aos_from_nic, sizeof(header)));
  CHECK(fread(&rep, sizeof(rep), 1, board) == 1);
#endif
  CHECK(now() < board_until && rep.magic == AOS_LINK_MAGIC &&
        rep.sequence == req->sequence && rep.map == req->map &&
        rep.offset == req->offset && rep.count == req->count &&
        aos_link_output_valid(&rep));
  if (status == AOS_LINK_OK && rep.status == AOS_LINK_FAILED) {
    fprintf(stderr, "failed child %u %u %u %u\n", identity.slot,
            req->map, req->offset, req->count);
    exit(2);
  }
  CHECK(rep.status == status);
  if (status == AOS_LINK_OK)
    accept_result(req, &rep, data);
}
static void expect_denial(const struct aos_link_request *req) {
  exchange(req, AOS_LINK_REJECT, NULL, NULL);
}
#else

static void board_send(const struct aos_link_request *req) {
  board_write(req, sizeof(*req));
}

static const char *board_reply(const char *prefix) {
  static char line[2048];
  while (now() < board_until && fgets(line, sizeof(line), board)) {
    fputs(line, stdout);
    CHECK(!strstr(line, "[child-spawn-parent] FAIL"));
    size_t n = strlen(line);
    CHECK(n && line[n - 1] == '\n');
    line[--n] = 0;
    if (n && line[n - 1] == '\r')
      line[--n] = 0;
    if (!strncmp(line, "CM5_", 4)) {
      CHECK(!strchr(line, '\r'));
      CHECK(now() < board_until && !strncmp(line, prefix, strlen(prefix)));
      return line + strlen(prefix);
    }
  }
  CHECK(0);
  return NULL;
}

static void expect_denial(const struct aos_link_request *req) {
  board_send(req);
  CHECK(!*board_reply(AOS_LINK_DENIED));
}
#endif
static void board_start(int64_t until) {
  const char *path = getenv("CM5_BOARD");
  struct sockaddr_un addr = {.sun_family = AF_UNIX};
  CHECK(path && strlen(path) < sizeof(addr.sun_path));
  strcpy(addr.sun_path, path);
  int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, 0);
  CHECK(fd >= 0 && now() < until &&
        !connect(fd, (struct sockaddr *)&addr, sizeof(addr)));
  board_open(fd, until);
#ifndef CM5_ETHERNET
  CHECK(!*board_reply(AOS_LINK_READY));
#endif
  struct aos_link_request test = {
      .magic = AOS_LINK_MAGIC, .map = 1, .count = 1};
#ifdef CM5_ETHERNET
#ifdef CM5_AUTH
  CHECK(fread(&credentials, sizeof(credentials), 1, stdin) == 1 &&
        aos_link_boot_valid(&credentials) && credentials.slot == identity.slot);
  fclose(stdin);
  // Without authentication this would launch a child and consume sequence 1.
  test.map = credentials.prior_maps + 1;
#ifdef CM5_BOUND_LAUNCH
  CHECK(credentials.mode == AOS_LINK_STENCIL ||
        credentials.mode == AOS_LINK_PARKED);
  if (credentials.mode == AOS_LINK_STENCIL) {
    test.count = AOS_LINK_WORDS;
    CHECK(aos_link_stencil_words(test.map, 0, test.count, test.input));
  }
#endif
  test.sequence = 1;
  for (int j = 3; j <= 6; j++)
    board_frame(&test, j, NULL);
  test.sequence = 0;
#endif
  board_frame(&test, 1, NULL);
  board_frame(&test, 2, NULL);
#endif
  expect_denial(&test);
  test.sequence = sequence;
#ifdef CM5_AUTH
  if (credentials.mode == AOS_LINK_PARKED) {
    expect_denial(&test);
    puts("parked work denied");
    return;
  }
  if (credentials.prior_maps) {
    // Keep the four-refusal limit. Before the final map, also try END
    // without doing work. None of these may consume sequence one.
    int early_end = credentials.prior_maps == AOS_LINK_MAPS - 1 &&
                    identity.slot == 5;
    if (early_end) {
      test.map = test.count = 0;
      memset(test.input, 0, sizeof(test.input));
    } else {
      test.map = credentials.prior_maps + (identity.slot % 2 ? 2 : 0);
#ifdef CM5_BOUND_LAUNCH
      // Isolate a stale or skipped map from a wrong-input rejection.
      if (test.map <= AOS_LINK_MAPS)
        CHECK(aos_link_stencil_words(test.map, 0, test.count, test.input));
#endif
    }
    expect_denial(&test);
    puts(early_end ? "early finish denied" : "wrong initial map denied");
    return;
  }
#ifdef CM5_BOUND_LAUNCH
  // All six signed requests pass generic range and packed-word checks.
  // The parent must deny these before consuming application sequence 1.
  unsigned slot = identity.slot;
  if (slot == 3 || slot == 5) {
    --test.count;
    test.input[test.count] = 0;
  }
  if (slot >= 4) {
    test.offset = slot == 4 ? 1 : AOS_LINK_POINTS - test.count;
    CHECK(aos_link_stencil_words(test.map, test.offset, test.count, test.input));
  }
  if (slot < 3 || slot == 5) {
    unsigned index = slot == 0 ? 0 : slot == 1 ? test.count / 2 : test.count - 1;
    test.input[index] ^= 1u << (slot % 3 * 8);
  }
  expect_denial(&test);
  return;
#endif
  if (getenv("CM5_TEST_PADDING")) {
    // Otherwise valid one-point tile. Vary the first nonzero unused word.
    test.input[identity.slot ? AOS_LINK_WORDS - identity.slot : 1] = 1;
    expect_denial(&test);
    puts("tile padding denied");
    return;
  }
#endif
  test.offset = UINT32_MAX;
  expect_denial(&test);
}

#ifndef CM5_ETHERNET
static unsigned nibble(char c) {
  if (c >= '0' && c <= '9')
    return c - '0';
  CHECK(c >= 'a' && c <= 'f');
  return 10 + c - 'a';
}

#endif
static void board_tile(uint32_t *msg, uint32_t *data, SSL *session,
                       int64_t until) {
  board_until = until;
  unsigned n = msg[LENGTH];
  CHECK(n <= AOS_LINK_WORDS && msg[OFFSET] <= AOS_LINK_POINTS - n);
  struct aos_link_request req = {.magic = AOS_LINK_MAGIC,
                                 .sequence = sequence,
                                 .map = msg[MAP],
                                 .offset = msg[OFFSET],
                                 .count = n};
  memcpy(req.input, data, 4 * n);
#ifndef CM5_PINNED_V4
  if (getenv("CM5_CUT_BOARD") && msg[MAP] == 5) {
    printf("cut before send %u %u %u\n", identity.slot, msg[MAP], msg[OFFSET]);
    raise(SIGSTOP);
  }
#endif
#ifdef CM5_ETHERNET
  const struct board_dispatch dispatch = {session, until};
  exchange(&req, AOS_LINK_OK, data, &dispatch);
#if defined(CM5_AUTH) && !defined(CM5_PINNED_V4)
  // Test the ambiguous outcome after native execution and before TLS delivery.
  if (getenv("CM5_CUT_GATEWAY") && msg[MAP] == 5) {
    CHECK(!msg[ATTEMPT]);
    printf("uncredited %u %u %u %u %u\n", identity.slot, msg[MAP], msg[OFFSET],
           n, msg[ATTEMPT]);
    fflush(stdout);
    raise(SIGSTOP);
    CHECK(0);
  }
#endif
#else
  (void)session;
  board_send(&req);
  char prefix[64];
  snprintf(prefix, sizeof(prefix), AOS_LINK_RESULT "%u %u %u ", sequence,
           msg[MAP], msg[OFFSET]);
  const char *hex = board_reply(prefix);
  CHECK(strlen(hex) == 2 * n);
  struct aos_link_response rep = {.status = AOS_LINK_OK, .count = n};
  for (unsigned i = 0; i < n; i++)
    rep.output[i] = 16 * nibble(hex[2 * i]) + nibble(hex[2 * i + 1]);
  accept_result(&req, &rep, data);
#endif
  if (sequence == 1) {
    // Replay the exact accepted request before reporting its completion.
    expect_denial(&req);
    puts("replay denied");
#ifdef CM5_AUTH
#ifndef CM5_PINNED_V4
    if (!getenv("CM5_TEST_PADDING"))
#endif
    {
      // Fresh transport number and next application sequence. Reuse the
      // whole first range on slot zero and cross an edge on each other slot.
      req.sequence++;
      if (identity.slot && n > identity.slot) {
        unsigned shift = n - identity.slot;
        if (req.offset >= shift &&
            (identity.slot & 1 || req.offset + n + shift > AOS_LINK_POINTS))
          req.offset -= shift;
        else
          req.offset += shift;
      }
      expect_denial(&req);
      puts("overlap denied");
    }
#endif
  }
  sequence++;
  printf("completed %u %u %u %u %u\n", identity.slot, msg[MAP], msg[OFFSET], n,
         msg[ATTEMPT]);
}

static bool board_finish(SSL *session, int64_t until) {
  board_until = until;
  (void)session;
  bool finished = true;
  struct aos_link_request end = {.magic = AOS_LINK_MAGIC, .sequence = sequence};
#ifdef CM5_ETHERNET
  const struct board_dispatch dispatch = {session, until};
#if defined(CM5_AUTH) && !defined(CM5_PINNED_V4)
  if (getenv("CM5_TEST_PADDING")) {
    struct aos_link_request dirty = end;
    dirty.input[identity.slot] = UINT32_MAX;
    expect_denial(&dirty);
    puts("end padding denied");
    require_current(session, "finish");
  }
#endif
#ifdef CM5_AUTH
  if (credentials.mode == AOS_LINK_PARKED) {
    CHECK(sequence == 1);
    expect_denial(&end);
    puts("parked finish denied");
    finished = false;
    if (identity.version == FINISH_VERSION) {
      end.offset = AOS_LINK_RETIRE;
#ifdef CM5_NATIVE_RESTART_TEST
      end.input[identity.slot] = 1;
      require_current(session, "malformed retirement probe");
      expect_denial(&end);
      puts("dirty retirement denied");
      end.input[identity.slot] = 0;
      if (!identity.slot && getenv("CM5_TEST_RETIRE_WITHDRAW") &&
          !strcmp(getenv("CM5_TEST_RETIRE_WITHDRAW"), "1")) {
        fprintf(stderr, "gateway paused before retirement\n");
        raise(SIGSTOP);
      }
#endif
      /* Waiting for a signed denial can outlive the caller's authority. */
      require_current(session, "retirement");
      exchange(&end, AOS_LINK_RETIRED, NULL, &dispatch);
      puts("parked session retired");
      finished = true;
    }
  } else
#endif
    exchange(&end, AOS_LINK_END, NULL, &dispatch);
#else
  board_send(&end);
  char count[16];
  snprintf(count, sizeof(count), "%u", sequence - 1);
  CHECK(!strcmp(board_reply(AOS_LINK_DONE), count));
#endif
  fclose(board);
  close(board_fd);
#ifdef CM5_AUTH
  OPENSSL_cleanse(&credentials, sizeof(credentials));
#endif
  return finished;
}
