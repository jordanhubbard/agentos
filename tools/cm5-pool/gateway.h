// SPDX-License-Identifier: BSD-2-Clause
// Host-only bridge for the private Arm virt qualification fixture.
#pragma once
#include "contracts/compute_link.h"
#include <sys/un.h>

static FILE *board;
static unsigned sequence = 1;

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
  CHECK(board && !*board_reply(AOS_LINK_READY));
  struct aos_link_request test = {
      .magic = AOS_LINK_MAGIC, .map = 1, .count = 1};
  board_send(&test); // expired sequence
  CHECK(!*board_reply(AOS_LINK_DENIED));
  test.sequence = sequence;
  test.offset = UINT32_MAX;
  board_send(&test);
  CHECK(!*board_reply(AOS_LINK_DENIED));
}

static unsigned nibble(char c) {
  if (c >= '0' && c <= '9')
    return c - '0';
  CHECK(c >= 'a' && c <= 'f');
  return 10 + c - 'a';
}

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
  board_send(&req);
  char prefix[64];
  snprintf(prefix, sizeof(prefix), AOS_LINK_RESULT "%u %u %u ", sequence,
           msg[MAP], msg[OFFSET]);
  const char *hex = board_reply(prefix);
  CHECK(strlen(hex) == 2 * n);
  for (unsigned i = 0; i < n; i++)
    data[i] = 16 * nibble(hex[2 * i]) + nibble(hex[2 * i + 1]);
  if (sequence == 1) {
    // Replay the exact accepted request before reporting its completion.
    board_send(&req);
    CHECK(!*board_reply(AOS_LINK_DENIED));
    puts("replay denied");
  }
  sequence++;
  printf("completed %u %u %u %u %u\n", identity.slot, msg[MAP], msg[OFFSET], n,
         msg[ATTEMPT]);
}

static void board_finish(void) {
  struct aos_link_request end = {.magic = AOS_LINK_MAGIC, .sequence = sequence};
  board_send(&end);
  char count[16];
  snprintf(count, sizeof(count), "%u", sequence - 1);
  CHECK(!strcmp(board_reply(AOS_LINK_DONE), count));
  fclose(board);
}
