// SPDX-License-Identifier: BSD-2-Clause
// Test-only coordinator. The six workers use the normal request reader.
static void check_generated(SSL *s, uint32_t map, uint32_t offset) {
  uint32_t request[] = {map, offset, POOL_CORES, 0, CPU_ONLY, 0};
  uint32_t reply[HEADER_WORDS + 1 + POOL_CORES];
  int64_t until = now() + DEADLINE;
  CHECK(transfer(s, request, sizeof(request), true, until));
  CHECK(transfer(s, reply, sizeof(reply), false, until));
  CHECK(!memcmp(request, reply, HEADER_WORDS * sizeof(uint32_t)) &&
        !reply[HEADER_WORDS]);
  CHECK(pool_verify(CPU_ONLY, NULL, offset, reply + HEADER_WORDS + 1,
                    POOL_CORES));
}

// Valid split records must work. Once the request is complete a worker
// cannot receive another command until it answers the current one.
static int test_request_tails(void) {
  enum { HEAD = HEADER_WORDS + 2 };
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    SSL *s = peers[i].tls;
    uint32_t frame[HEAD + POOL_CORES + HEAD] = {
        1, 0, POOL_CORES, 0, CPU_ONLY, 1, 15, 16, 17, 18};
    uint32_t reply[HEADER_WORDS + 1 + POOL_CORES];
    size_t n = (HEAD + POOL_CORES) * sizeof(uint32_t);
    int64_t until = now() + DEADLINE;
    // Split inside the header or the payload, including the last word.
    size_t split = i % 2 ? n - 1 : 3;
    CHECK(transfer(s, frame, split, true, until));
    CHECK(transfer(s, (unsigned char *)frame + split, n - split, true, until));
    CHECK(transfer(s, reply, sizeof(reply), false, until));
    CHECK(!memcmp(frame, reply, HEADER_WORDS * sizeof(uint32_t)) &&
          !reply[HEADER_WORDS] &&
          pool_verify(CPU_ONLY, frame + HEAD, 0, reply + HEADER_WORDS + 1, POOL_CORES));
    printf("verified split tile slot %u\n", i);
    frame[MAP] = 2;
    if (i < 2) {
      frame[HEADER_WORDS + 1] = 0;
      n = HEAD * sizeof(uint32_t);
    } else if (i >= 4) {
      memset(frame, 0, sizeof(frame));
      n = HEAD * sizeof(uint32_t);
    }
    // Trailing zeroes are either a partial or a complete finish command.
    memset((unsigned char *)frame + n, 0, HEAD * sizeof(uint32_t));
    size_t extra = i % 2 ? HEAD * sizeof(uint32_t) : 1;
    size_t prefix = i == 2 ? HEAD * sizeof(uint32_t) : 0;
    if (prefix)
      CHECK(transfer(s, frame, prefix, true, until));
    CHECK(transfer(s, (unsigned char *)frame + prefix, n + extra - prefix,
                   true, until));
  }
  unsigned replies = 0;
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    int64_t until = now() + 5000;
    unsigned char byte;
    bool answered = transfer(peers[i].tls, &byte, 1, false, until);
    CHECK(now() < until);
    if (answered)
      ++replies;
    printf("overlong slot %u answered=%u\n", i, (unsigned)answered);
    drop(peers[i].tls);
  }
  CHECK(!replies);
  return 0;
}

// All four partial frames begin together. A new timeout at the end of
// the header would allow both the generated and supplied tiles to run.
static int test_request_clock(void) {
  uint32_t header[] = {1, 0, POOL_CORES, 0, CPU_ONLY, 0};
  uint32_t input[POOL_CORES] = {15, 16, 17, 18};
  unsigned char *bytes = (unsigned char *)header;
  for (unsigned i = 0; i < 4; ++i)
    CHECK(transfer(peers[i].tls, bytes, 1, true, now() + SEND_MS));
  int64_t started = now();
  CHECK(!sleep(16));
  header[HEADER_WORDS + 1] = 1;
  for (unsigned i = 2; i < 4; ++i)
    CHECK(transfer(peers[i].tls, bytes + 1, sizeof(header) - 1, true,
                   now() + SEND_MS));
  CHECK(!sleep(16));
  int64_t elapsed = now() - started;
  CHECK(elapsed > DEADLINE);
  printf("partial commands held %lld ms\n", (long long)elapsed);
  header[HEADER_WORDS + 1] = 0;
  unsigned answered = 0;
  for (unsigned i = 0; i < 4; ++i) {
    SSL *s = peers[i].tls;
    int64_t until = now() + 5000;
    unsigned char byte;
    bool sent = i < 2 ? transfer(s, bytes + 1, sizeof(header) - 1, true, until)
                      : transfer(s, input, sizeof(input), true, until);
    bool reply = sent && transfer(s, &byte, 1, false, until);
    CHECK(now() < until);
    printf("late slot %u answered=%u\n", i, (unsigned)reply);
    answered += reply;
    drop(s);
  }
  for (unsigned i = 4; i < POOL_NODES; ++i) {
    SSL *s = peers[i].tls;
    check_generated(s, 1, 0);
    printf("verified idle slot %u\n", i);
    memset(header, 0, sizeof(header));
    CHECK(transfer(s, header, sizeof(header), true, now() + SEND_MS));
    drop(s);
  }
  CHECK(!answered);
  return 0;
}

// Deliver the last bytes late enough that a fresh execution watchdog
// would outlive the command. Both children stop inside compute_tile.
static int test_execution_clock(void) {
  uint32_t request[] = {5, 8193, POOL_CORES, 0, CPU_ONLY, 0};
  uint32_t input[POOL_CORES] = {15, 16, 17, 18};
  unsigned char *bytes = (unsigned char *)request;
  int64_t start = now();
  CHECK(transfer(peers[1].tls, bytes, 1, true, start + SEND_MS));
  request[HEADER_WORDS + 1] = 1;
  CHECK(transfer(peers[2].tls, request, sizeof(request), true, start + SEND_MS));
  CHECK(!sleep(24));
  request[HEADER_WORDS + 1] = 0;
  CHECK(transfer(peers[1].tls, bytes + 1, sizeof(request) - 1, true,
                 now() + SEND_MS));
  CHECK(transfer(peers[2].tls, input, sizeof(input), true, now() + SEND_MS));
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    if (i == 1 || i == 2)
      continue;
    SSL *s = peers[i].tls;
    check_generated(s, 1, 0);
    printf("verified live slot %u\n", i);
    uint32_t finish[HEADER_WORDS + 2] = {0};
    CHECK(transfer(s, finish, sizeof(finish), true, now() + SEND_MS));
    drop(s);
  }
  for (unsigned i = 1; i <= 2; ++i) {
    unsigned char byte;
    CHECK(!transfer(peers[i].tls, &byte, 1, false, start + 44000));
    int64_t elapsed = now() - start;
    printf("stopped slot %u closed after %lld ms\n", i, (long long)elapsed);
    CHECK(elapsed >= DEADLINE);
    drop(peers[i].tls);
  }
  CHECK(now() - start < DEADLINE + 5000);
  return 0;
}

static int test_requests(const char *scenario) {
  if (!strcmp(scenario, "execution-clock"))
    return test_execution_clock();
  if (!strcmp(scenario, "request-clock"))
    return test_request_clock();
  if (!strcmp(scenario, "request-tail"))
    return test_request_tails();
  // Disjoint ranges may run in reverse order. A worker can skip a map
  // entirely, then receive the same range again under the new generation.
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    SSL *s = peers[i].tls;
    check_generated(s, 1, 8);
    check_generated(s, 1, 4);
    check_generated(s, 3, 8);
  }
  for (unsigned j = 1; j < POOL_TILES; ++j)
    check_generated(peers[5].tls, 3, 8 + j * POOL_CORES);
  puts("verified 41 generated tiles before invalid requests");

  uint32_t conflict[][HEADER_WORDS + 2] = {
      {3, 8, 4, 1, CPU_ONLY, 0},
      {3, 5, 4, 0, CPU_ONLY, 0},
      {3, 4, 4, 0, CPU_THEN_COMPUTE, 0},
      {3, 4, 4, 0, CPU_ONLY, 1}, // no payload follows
      {0, 0, 0, 0, 0, 1},
      {3, 4, 4, 0, CPU_ONLY, 0},
  };
  uint32_t malformed[][HEADER_WORDS + 2] = {
      {2, 4, 4, 0, CPU_ONLY, 0},
      {3, UINT32_MAX - 1, 4, 0, CPU_ONLY, 0},
      {3, 4, POOL_CORES - 1, 0, CPU_ONLY, 0},
      {3, 4, POOL_MAX_CHUNK + 1, 0, CPU_ONLY, 0},
      {3, 4, 4, 2, CPU_ONLY, 0},
      {3, 4, 4, 0, CPU_ONLY, 2},
  };
  _Static_assert(sizeof(conflict) == sizeof(malformed) &&
                     sizeof(conflict) / sizeof(conflict[0]) == POOL_NODES,
                 "one invalid request per worker");
  uint32_t (*invalid)[HEADER_WORDS + 2] =
      !strcmp(scenario, "requests") ? conflict : malformed;
  int64_t until = now() + 5000;
  for (unsigned i = 0; i < POOL_NODES; ++i)
    CHECK(transfer(peers[i].tls, invalid[i], sizeof(invalid[i]), true, until));
  for (unsigned i = 0; i < POOL_NODES; ++i) {
    unsigned char byte;
    bool answered = transfer(peers[i].tls, &byte, 1, false, until);
    printf("invalid slot %u answered=%u\n", i, (unsigned)answered);
    CHECK(!answered && now() < until);
    drop(peers[i].tls);
  }
  return 0;
}
