// SPDX-License-Identifier: BSD-2-Clause
// Host-only bridge for the private Arm virt qualification fixture.
#pragma once
#include "contracts/compute_link.h"
#include <sys/un.h>

static FILE *board;
static unsigned sequence = 1;
#ifdef CM5_ETHERNET
// QEMU stream netdev prefixes each frame with its big-endian length.
static void board_frame(const struct aos_link_request *req, int probe) {
  uint8_t wire[4 + sizeof(aos_to_board) + sizeof(*req)];
  uint32_t size = sizeof(wire) - 4 - (probe == 2);
  uint32_t len = htonl(size);
  memcpy(wire, &len, 4);
  memcpy(wire + 4, aos_to_board, sizeof(aos_to_board));
  if (probe == 1)
    wire[4 + 11] ^= 1; // foreign source
  memcpy(wire + 4 + sizeof(aos_to_board), req, sizeof(*req));
  CHECK(send(fileno(board), wire, size + 4, MSG_NOSIGNAL) == (ssize_t)size + 4);
}
static void exchange(const struct aos_link_request *req, unsigned status,
                     uint32_t *data) {
  board_frame(req, 0);
  uint32_t len;
  uint8_t header[14];
  struct aos_link_response rep;
  CHECK(fread(&len, 4, 1, board) == 1 &&
        ntohl(len) == sizeof(header) + sizeof(rep));
  CHECK(fread(header, sizeof(header), 1, board) == 1 &&
        !memcmp(header, aos_from_nic, sizeof(header)));
  CHECK(fread(&rep, sizeof(rep), 1, board) == 1 &&
        rep.magic == AOS_LINK_MAGIC && rep.status == status &&
        rep.sequence == req->sequence && rep.map == req->map &&
        rep.offset == req->offset && rep.count == req->count);
  if (status == AOS_LINK_OK) {
    CHECK(data && rep.count <= AOS_LINK_WORDS);
    for (unsigned i = 0; i < rep.count; i++)
      data[i] = rep.output[i];
  }
}
static void expect_denial(const struct aos_link_request *req) {
  exchange(req, AOS_LINK_REJECT, NULL);
}
#else

static void board_send(const struct aos_link_request *req) {
  CHECK(send(fileno(board), req, sizeof(*req), MSG_NOSIGNAL) == sizeof(*req));
}

static const char *board_reply(const char *prefix) {
  static char line[2048];
  int64_t deadline = now() + DEADLINE;
  while (now() < deadline && fgets(line, sizeof(line), board)) {
    fputs(line, stdout);
    CHECK(!strstr(line, "[child-spawn-parent] FAIL"));
    size_t n = strlen(line);
    CHECK(n && line[n - 1] == '\n');
    line[strcspn(line, "\r\n")] = 0;
    if (!strncmp(line, "CM5_", 4)) {
      CHECK(!strncmp(line, prefix, strlen(prefix)));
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
static void board_start(void) {
  const char *path = getenv("CM5_BOARD");
  struct sockaddr_un addr = {.sun_family = AF_UNIX};
  CHECK(path && strlen(path) < sizeof(addr.sun_path));
  strcpy(addr.sun_path, path);
  int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
  struct timeval timeout = {.tv_sec = DEADLINE / 1000};
  CHECK(fd >= 0 && !connect(fd, (struct sockaddr *)&addr, sizeof(addr)));
  CHECK(!setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &timeout, sizeof(timeout)));
  CHECK(!setsockopt(fd, SOL_SOCKET, SO_SNDTIMEO, &timeout, sizeof(timeout)));
  board = fdopen(fd, "r");
  CHECK(board);
#ifndef CM5_ETHERNET
  CHECK(!*board_reply(AOS_LINK_READY));
#endif
  struct aos_link_request test = {
      .magic = AOS_LINK_MAGIC, .map = 1, .count = 1};
#ifdef CM5_ETHERNET
  board_frame(&test, 1);
  board_frame(&test, 2);
#endif
  expect_denial(&test);
  test.sequence = sequence;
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
static void board_tile(uint32_t *msg, uint32_t *data) {
  unsigned n = msg[LENGTH];
  CHECK(n <= AOS_LINK_WORDS && msg[OFFSET] <= AOS_LINK_POINTS - n);
  struct aos_link_request req = {.magic = AOS_LINK_MAGIC,
                                 .sequence = sequence,
                                 .map = msg[MAP],
                                 .offset = msg[OFFSET],
                                 .count = n};
  memcpy(req.input, data, 4 * n);
  if (getenv("CM5_CUT_BOARD") && msg[MAP] == 5) {
    printf("cut before send %u %u %u\n", identity.slot, msg[MAP], msg[OFFSET]);
    raise(SIGSTOP);
  }
#ifdef CM5_ETHERNET
  exchange(&req, AOS_LINK_OK, data);
#else
  board_send(&req);
  char prefix[64];
  snprintf(prefix, sizeof(prefix), AOS_LINK_RESULT "%u %u %u ", sequence,
           msg[MAP], msg[OFFSET]);
  const char *hex = board_reply(prefix);
  CHECK(strlen(hex) == 2 * n);
  for (unsigned i = 0; i < n; i++)
    data[i] = 16 * nibble(hex[2 * i]) + nibble(hex[2 * i + 1]);
#endif
  if (sequence == 1) {
    // Replay the exact accepted request before reporting its completion.
    expect_denial(&req);
    puts("replay denied");
  }
  sequence++;
  printf("completed %u %u %u %u %u\n", identity.slot, msg[MAP], msg[OFFSET], n,
         msg[ATTEMPT]);
}

static void board_finish(void) {
  struct aos_link_request end = {.magic = AOS_LINK_MAGIC, .sequence = sequence};
#ifdef CM5_ETHERNET
  exchange(&end, AOS_LINK_END, NULL);
#else
  board_send(&end);
  char count[16];
  snprintf(count, sizeof(count), "%u", sequence - 1);
  CHECK(!strcmp(board_reply(AOS_LINK_DONE), count));
#endif
  fclose(board);
}
