// SPDX-License-Identifier: BSD-2-Clause
#include "../trace-pair-span/span.h"
static unsigned fallbacks;
#define start_pair(...) (++fallbacks, start_pair(__VA_ARGS__))
#include "credit.h"
#undef start_pair
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void check(uint32_t saved, uint32_t head, uint32_t tail, uint32_t magic)
{
    aos_log_ring_t a, b;
    memset(&a, 0x5b, sizeof(a));
    a.head = head;
    a.tail = tail;
    a.magic = magic;
    a.lost_writes = UINT32_MAX;
    b = a;
    const char line[] = "peer 043 status ok\n";
    _Static_assert(sizeof(line) == DIRECT_BYTES + 1, "direct record");
    uint32_t actual = UINT32_MAX, expected = UINT32_MAX;
    fallbacks = 0;
    int ok = start_drained(&a, line, &actual, saved);
    assert(fallbacks == 1);
    assert(ok == start_pair(&b, line, &expected));
    assert(actual == expected);
    assert(!memcmp(&a, &b, sizeof(a)));
}

static void cycles(void)
{
    aos_log_ring_t ring = {.magic = AOS_LOG_MAGIC};
    const char direct[] = "peer 043 status ok\n";
    char line[BATCH_BYTES];
    memset(line, 'A', sizeof(line));
    line[BATCH_BYTES - 1] = '\n';
    uint32_t drained = UINT32_MAX;
    assert(aos_log_ring_write(&ring, "pressure collector ready\n") == 25);
    ring.tail = ring.head;
    fallbacks = 0;
    for (unsigned i = 1; i <= 100; ++i) {
        uint32_t token;
        unsigned old = fallbacks;
        assert(start_drained(&ring, direct, &token, drained));
        assert(fallbacks - old == (unsigned)(i == 1 || i == 44 || i == 87));
        char *p = decision_span(&ring, line, token);
        memset(p, 'A', DECISIONS);
        assert(publish_span(&ring, line, token));
        assert(ring.head == (25 + i * PAIR_BYTES) % AOS_LOG_DATA);
        __atomic_store_n(&ring.tail, ring.head, __ATOMIC_RELEASE);
        drained = __atomic_load_n(&ring.tail, __ATOMIC_ACQUIRE);
    }
    assert(fallbacks == 3 && !ring.lost_writes);
    puts("PASS 100 host pairs, 97 reuses and fallback on 1, 44, 87");
}

int main(void)
{
    cycles();
    for (uint32_t h = 0; h < AOS_LOG_DATA; ++h) {
        uint32_t next = (h + 1) % AOS_LOG_DATA;
        check(h, h, h, 0);
        check(h, h, next, AOS_LOG_MAGIC);
        check(h, next, h, AOS_LOG_MAGIC);
        check(h, next, next, AOS_LOG_MAGIC);
        check(h, h, AOS_LOG_DATA, AOS_LOG_MAGIC);
        check(h, UINT32_MAX, h, AOS_LOG_MAGIC);
        check(UINT32_MAX, h, h, AOS_LOG_MAGIC);
    }
    puts("PASS 4080 offsets, stale, unavailable and malformed cursor fallback");
}
