// SPDX-License-Identifier: BSD-2-Clause
#include "contracts/compute_link.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void reject(struct aos_link_history *history, struct aos_link_request r) {
  struct aos_link_history saved = *history;
  assert(!aos_link_admit(history, &r));
  assert(!memcmp(&saved, history, sizeof(saved)));
}

int main(void) {
  struct aos_link_history base = {0};
  struct aos_link_request r = {.map = 1, .offset = 96, .count = 96};
  assert(aos_link_admit(&base, &r));
  // Independent per-point oracle, including both adjacent boundaries.
  unsigned cases = 0;
  for (r.count = 1; r.count <= AOS_LINK_WORDS; ++r.count) {
    for (r.offset = 0; r.offset <= AOS_LINK_POINTS - r.count; ++r.offset) {
      struct aos_link_history h = base;
      unsigned conflict = 0;
      for (unsigned i = 0; i < r.count; ++i)
        conflict |= (r.offset + i) / 96 == 1;
      if (conflict)
        reject(&h, r);
      else {
        assert(aos_link_admit(&h, &r) && h.used == 2);
        reject(&h, r);
      }
      ++cases;
    }
  }

  r = (struct aos_link_request){.map = 2, .offset = 96, .count = 96};
  r.input[95] = 1u << 24;
  reject(&base, r);
  r.input[95] = 0;
  r.map = 1;
  reject(&base, r);
  r.map = 3;
  reject(&base, r);
  r.map = 2;
  r.offset = UINT32_MAX;
  reject(&base, r);
  r.offset = 96;
  r.count = UINT32_MAX;
  reject(&base, r);
  r.count = 0;
  reject(&base, r);
  r.count = 96;
  assert(aos_link_admit(&base, &r) && base.map == 2 && base.used == 1);
  r.map = 1;
  reject(&base, r);
  r.map = 2;
  r.count = 1;
  for (unsigned i = 1; i < AOS_LINK_RANGES; ++i) {
    r.offset = AOS_LINK_RANGES - i;
    assert(aos_link_admit(&base, &r));
  }
  r.offset = 0;
  reject(&base, r);
  for (r.map = 3; r.map <= AOS_LINK_MAPS; ++r.map)
    assert(aos_link_admit(&base, &r) && base.used == 1);
  reject(&base, r);
  printf("{\"intervals\":%u,\"map_transitions\":true,\"capacity\":%u}\n",
         cases, AOS_LINK_RANGES);
}
