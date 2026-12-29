// SPDX-License-Identifier: BSD-2-Clause
// Host-side check for one Ethernet board's private serial capture.
#pragma once
#include "contracts/compute_tile.h"
#include <inttypes.h>
#define BUDGET_FAILURE "[child-spawn-parent] FAIL tile CPU allowance"

static uint64_t charge_number(char **p, char delimiter) {
  char *end;
  TEST(**p >= '0' && **p <= '9' && (**p != '0' || (*p)[1] == delimiter));
  errno = 0;
  uint64_t value = strtoull(*p, &end, 10);
  TEST(!errno && *end == delimiter);
  *p = end + 1;
  return value;
}

static void verify_tile_budget(const char *serial, unsigned results,
                               unsigned failed, int expect_excess, int startup) {
  FILE *f = fopen(serial, "r");
  TEST(f);
  char *line = NULL;
  size_t capacity = 0;
  ssize_t n;
  unsigned generations = 0, completed = 0, ready = 0, rejected = 0;
  uint64_t elapsed = 0, charged = 0;
  while ((n = getline(&line, &capacity, f)) >= 0) {
    TEST(!memchr(line, 0, n));
    if (strstr(line, "tile-sc")) {
      TEST(!strncmp(line, "tile-sc ", 8));
      TEST(generations < AOS_CHILD_GENERATIONS && !rejected);
      if (generations >= AOS_TILE_PROBES)
        TEST(ready && generations == AOS_TILE_PROBES + completed);
      char *p = line + 8;
      TEST(charge_number(&p, ' ') == ++generations);
      uint64_t us = charge_number(&p, ' ');
      uint64_t ticks = charge_number(&p, '\n');
      TEST(!*p && ticks > elapsed && ticks <= UINT64_C(240) * AOS_CHILD_PEER_HZ);
      TEST(us && us <= (ticks - elapsed) * 2 / 125);
      charged += us;
      elapsed = ticks;
      /* Only the injected fault may cross the cap, exactly on the
       * terminal failed generation after the last credited result. */
      if (expect_excess && generations == (startup ? 1 : AOS_TILE_PROBES + results + 1))
        TEST(charged > AOS_CHILD_REUSE_BUDGET_US + elapsed / 6250);
      else
        TEST(charged <= AOS_CHILD_REUSE_BUDGET_US + elapsed / 6250);
    } else if (!strcmp(line, AOS_LINK_READY "\n")) {
      TEST(!ready && generations == AOS_TILE_PROBES);
      ready = 1;
    } else if (!strncmp(line, AOS_LINK_RESULT, sizeof(AOS_LINK_RESULT) - 1)) {
      TEST(ready && !rejected && generations == AOS_TILE_PROBES + completed + 1);
      ++completed;
    } else if (!strcmp(line, "CM5_FAILED_TILE_REVOKED\n")) {
      TEST(ready && !rejected && generations == AOS_TILE_PROBES + completed + 1);
      rejected = 1;
    }
  }
  free(line);
  TEST(!ferror(f) && feof(f) && !fclose(f));
  TEST(ready == !startup && completed == results && rejected == failed);
  TEST(generations == (startup && expect_excess ? 1 : AOS_TILE_PROBES + results + failed));
}
