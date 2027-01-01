// SPDX-License-Identifier: BSD-2-Clause
#define CM5_ETHERNET 1
#define CM5_AUTH 1
#include "contracts/compute_link.h"
#include <assert.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>

static void reject(struct aos_link_history *history, struct aos_link_request r) {
  struct aos_link_history saved = *history;
  assert(!aos_link_admit(history, &r));
  assert(!memcmp(&saved, history, sizeof(saved)));
}

static void check_padding(void) {
  struct aos_link_request end = {0};
  assert(aos_link_input_valid(&end));
  for (unsigned i = 0; i < AOS_LINK_WORDS; i++) {
    end.input[i] = UINT32_MAX;
    assert(!aos_link_input_valid(&end));
    end.input[i] = 0;
  }
  end.count = UINT32_MAX;
  assert(!aos_link_input_valid(&end));

  struct aos_link_response reply = {.status = AOS_LINK_OK};
  assert(!aos_link_output_valid(&reply));
  for (unsigned n = 1; n <= AOS_LINK_WORDS; n++) {
    reply.count = n;
    memset(reply.output, 0xff, n);
    assert(aos_link_output_valid(&reply));
    for (unsigned i = n; i < AOS_LINK_WORDS; i++) {
      reply.output[i] = 1;
      assert(!aos_link_output_valid(&reply));
      reply.output[i] = 0;
    }
  }
  reply.count = UINT32_MAX;
  assert(!aos_link_output_valid(&reply));
  memset(reply.output, 0, sizeof(reply.output));
  reply.status = AOS_LINK_FAILED;
  assert(!aos_link_output_valid(&reply));
  reply.count = 0;
  assert(!aos_link_output_valid(&reply));
  for (unsigned i = 0; i < AOS_LINK_WORDS; ++i) {
    reply.count = i + 1;
    assert(aos_link_output_valid(&reply));
    reply.output[i] = 1;
    assert(!aos_link_output_valid(&reply));
    reply.output[i] = 0;
  }
  reply.count = UINT32_MAX;
  reply.status = AOS_LINK_END;
  assert(!aos_link_output_valid(&reply));
  for (unsigned i = 0; i < AOS_LINK_WORDS; i++) {
    reply.status = AOS_LINK_REJECT;
    reply.count = UINT32_MAX; // echoed bad length
    assert(aos_link_output_valid(&reply));
    reply.output[i] = 1;
    assert(!aos_link_output_valid(&reply));
    reply.status = AOS_LINK_END;
    reply.count = 0;
    assert(!aos_link_output_valid(&reply));
    reply.output[i] = 0;
    assert(aos_link_output_valid(&reply));
  }
  reply.status = 0;
  assert(!aos_link_output_valid(&reply));
}

static void check_results(void) {
  struct aos_link_request req = {0};
  struct aos_link_response rep = {.status = AOS_LINK_OK};
  assert(!aos_link_stencil_matches(&req, &rep));
  for (unsigned n = 1; n <= AOS_LINK_WORDS; ++n) {
    req.count = rep.count = n;
    unsigned l = (n * 7) % 256, c = (n * 53) % 256, r = (n * 97) % 256;
    req.input[n - 1] = l | (c << 8) | (r << 16);
    rep.output[n - 1] = (l + 2 * c + r) / 4;
    assert(aos_link_stencil_matches(&req, &rep));
    for (unsigned i = 0; i < n; ++i) {
      rep.output[i] ^= 1;
      assert(aos_link_output_valid(&rep));
      assert(!aos_link_stencil_matches(&req, &rep));
      rep.output[i] ^= 1;
    }
  }
  rep.status = AOS_LINK_REJECT;
  assert(!aos_link_stencil_matches(&req, &rep));
  rep.status = AOS_LINK_OK;
  --rep.count;
  assert(!aos_link_stencil_matches(&req, &rep));
  req.count = rep.count = UINT32_MAX;
  assert(!aos_link_stencil_matches(&req, &rep));
}

static void reject_stencil(struct aos_link_history *h, struct aos_link_request r) {
  struct aos_link_history saved = *h;
  assert(!aos_link_stencil_admit(h, &r));
  assert(!memcmp(h, &saved, sizeof(saved)));
}

static void check_stencil(void) {
  enum { N = AOS_LINK_POINTS };
  uint32_t prev[N], next[N];
  for (unsigned i = 0; i < N; ++i)
    prev[i] = (i * 73 + i / 11) % 251;
  struct aos_link_history h = {0};
  struct aos_link_request r = {.count = AOS_LINK_WORDS};
  reject_stencil(&h, r);
  r.map = UINT32_MAX;
  reject_stencil(&h, r);
  for (unsigned m = 1; m <= AOS_LINK_MAPS; ++m) {
    // Compute the entire map independently. Start with its short tail
    // to exercise wraparound and rejected transitions with old history.
    for (unsigned end = N; end;) {
      unsigned off = (end - 1) / AOS_LINK_WORDS * AOS_LINK_WORDS;
      r = (struct aos_link_request){.map = m, .offset = off, .count = end - off};
      for (unsigned j = off; j < end; ++j) {
        unsigned l = prev[(j + N - 1) % N], c = prev[j], u = prev[(j + 1) % N];
        r.input[j - off] = l + 256 * c + 65536 * u;
        next[j] = (l + 2 * c + u) / 4;
      }
      for (unsigned j = 0; j < r.count; ++j) {
        for (unsigned b = 0; b < 32; b += 8) {
          r.input[j] ^= 1u << b;
          reject_stencil(&h, r);
          r.input[j] ^= 1u << b;
        }
      }
      struct aos_link_request short_tile = r;
      short_tile.input[--short_tile.count] = 0;
      reject_stencil(&h, short_tile);
      struct aos_link_request shifted = r;
      shifted.offset = UINT32_MAX;
      reject_stencil(&h, shifted);
      shifted.offset = off ? off - 1 : off + 1;
      assert(aos_link_stencil_words(m, shifted.offset, r.count, shifted.input));
      reject_stencil(&h, shifted);
      if (r.count < AOS_LINK_WORDS) {
        r.input[r.count] = 1;
        reject_stencil(&h, r);
        r.input[r.count] = 0;
      }
      assert(aos_link_stencil_admit(&h, &r));
      reject_stencil(&h, r);
      end = off;
    }
    assert(h.map == m && h.used == AOS_LINK_RANGES);
    memcpy(prev, next, sizeof(prev));
  }
}

static void check_retirement(void) {
  struct aos_link_request r = {.magic = AOS_LINK_MAGIC, .sequence = 1,
                               .offset = AOS_LINK_RETIRE};
  struct aos_link_response reply = {.magic = AOS_LINK_MAGIC,
                                    .status = AOS_LINK_RETIRED,
                                    .sequence = 1, .offset = AOS_LINK_RETIRE};
  assert(aos_link_retire_valid(AOS_LINK_PARKED, &r));
  assert(aos_link_output_valid(&reply));
  assert(!aos_link_retire_valid(AOS_LINK_STENCIL, &r));
  assert(!aos_link_retire_valid(AOS_LINK_RESUME, &r));
  assert(!aos_link_retire_valid(0, &r));
  for (unsigned i = 0; i < sizeof(r); ++i) {
    struct aos_link_request bad = r;
    ((unsigned char *)&bad)[i] ^= 1;
    assert(!aos_link_retire_valid(AOS_LINK_PARKED, &bad));
  }
  for (unsigned i = offsetof(struct aos_link_response, sequence);
       i < sizeof(reply); ++i) {
    struct aos_link_response bad = reply;
    ((unsigned char *)&bad)[i] ^= 1;
    assert(!aos_link_output_valid(&bad));
  }
}

int main(void) {
  check_retirement();
  check_stencil();
  check_results();
  check_padding();
  for (unsigned prior = 0; prior <= UINT8_MAX; ++prior) {
    struct aos_link_keys keys = {.slot = 5, .prior_maps = prior};
    assert(aos_link_boot_valid(&keys) == !prior);
    keys.mode = AOS_LINK_RESUME;
    assert(aos_link_boot_valid(&keys) == (prior && prior < AOS_LINK_MAPS));
    keys.mode = AOS_LINK_PARKED;
    assert(aos_link_boot_valid(&keys) == !prior);
    keys.mode = AOS_LINK_STENCIL;
    assert(aos_link_boot_valid(&keys) == (prior < AOS_LINK_MAPS));
    keys.slot = 6;
    assert(!aos_link_boot_valid(&keys));
    keys.mode = AOS_LINK_PARKED;
    assert(!aos_link_boot_valid(&keys));
    keys.mode = AOS_LINK_RESUME;
    assert(!aos_link_boot_valid(&keys));
    if (prior >= AOS_LINK_MAPS)
      continue;
    struct aos_link_history h = {.map = prior};
    for (unsigned map = 0; map <= AOS_LINK_MAPS + 1; map++)
      if (map != prior + 1)
        reject(&h, (struct aos_link_request){.map = map, .count = 1});
    assert(aos_link_admit(&h, &(struct aos_link_request){.map = prior + 1, .count = 1}));
    reject(&h, (struct aos_link_request){.map = prior, .count = 1});
  }
  struct aos_link_history base = {0};
  struct aos_link_request r = {.map = 1, .offset = 96, .count = 96};
  assert(aos_link_admit(&base, &r));
  // A bad first request for a new map must not retire the old map.
  unsigned padding = 0;
  for (unsigned n = 1; n < AOS_LINK_WORDS; n++) {
    struct aos_link_request bad = {.map = 2, .count = n};
    for (unsigned i = n; i < AOS_LINK_WORDS; i++) {
      bad.input[i] = 1;
      reject(&base, bad);
      bad.input[i] = 0;
      ++padding;
    }
  }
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
  printf("{\"intervals\":%u,\"map_transitions\":true,\"capacity\":%u,"
         "\"dirty_tiles\":%u}\n", cases, AOS_LINK_RANGES, padding);
}
