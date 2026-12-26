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

static int test_requests(const char *scenario) {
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
