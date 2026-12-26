// SPDX-License-Identifier: BSD-2-Clause
// Force constant lengths through the optimized writer. Compare the whole page.
#include <assert.h>
#include <platform/log_ring.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static unsigned append(aos_log_ring_t *ring, const char *data, unsigned n) {
  switch (n) {
#define SPAN(size)                                                             \
  case size:                                                                   \
    return aos_log_ring_append(ring, data, size)
    SPAN(0);
    SPAN(1);
    SPAN(2);
    SPAN(3);
    SPAN(4);
    SPAN(7);
    SPAN(8);
    SPAN(15);
    SPAN(16);
    SPAN(19);
    SPAN(31);
    SPAN(32);
    SPAN(63);
    SPAN(33);
    SPAN(64);
    SPAN(75);
    SPAN(95);
    SPAN(96);
    SPAN(97);
    SPAN(127);
    SPAN(128);
#undef SPAN
  default:
    abort();
  }
}

int main(void) {
  unsigned checks = 0;
  unsigned lengths[] = {0,  1,  2,  3,  4,  7,  8,  15, 16,  19, 31,
                        32, 33, 63, 64, 75, 95, 96, 97, 127, 128};
  for (unsigned k = 0; k < sizeof lengths / sizeof *lengths; ++k) {
    unsigned n = lengths[k];
    for (unsigned bias = 0; bias < 4; ++bias) {
      char *base = malloc((n ? n : 1) + bias);
      assert(base);
      char *src = base + bias;
      assert(src);
      for (unsigned i = 0; i < n; ++i)
        src[i] = 1 + i % 117;
      for (unsigned head = 0; head < AOS_LOG_DATA; ++head) {
        unsigned gaps[] = {0, 1, n, n + 1, n + 2};
        for (unsigned j = 0; j < sizeof gaps / sizeof *gaps; ++j) {
          aos_log_ring_t expected = {
              .magic = AOS_LOG_MAGIC,
              .lost_writes = UINT32_MAX,
              .head = head,
              .tail = (head + gaps[j]) % AOS_LOG_DATA,
          };
          memset(expected.data, 0xaa, sizeof expected.data);
          aos_log_ring_t actual = expected;
          unsigned copied = 0;
          while (copied < n) {
            unsigned next = (expected.head + 1) % AOS_LOG_DATA;
            if (next == expected.tail)
              break;
            expected.data[expected.head] = src[copied++];
            expected.head = next;
          }
          if (copied != n)
            ++expected.lost_writes;
          assert(append(&actual, src, n) == copied);
          assert(!memcmp(&actual, &expected, sizeof actual));
          ++checks;
        }
      }
      free(base);
    }
  }
  assert(checks == 1713600);
  printf("PASS %u constant-length page comparisons\n", checks);
}
