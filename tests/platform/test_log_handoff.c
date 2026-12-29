// SPDX-License-Identifier: BSD-2-Clause
/* Exercise two independent SPSC cursors. The consumer never consults a
 * producer-side result buffer, and no lock protects the shared bytes. */
#include <platform/log_ring.h>
#include <assert.h>
#include <pthread.h>
#include <sched.h>
#include <stdio.h>

enum { PEER = 19, BATCH = 75, PAIRS = 50000, FULL = AOS_LOG_DATA - 1,
       TOTAL = FULL + PAIRS * (PEER + BATCH) };
static aos_log_ring_t ring = {.magic = AOS_LOG_MAGIC, .lost_writes = UINT32_MAX - 31};

static uint8_t sample(unsigned pos)
{
    return 1 + (pos ^ (pos >> 8) ^ (pos >> 16)) % 251;
}

static void fill(char *dst, unsigned pos, unsigned len)
{
    for (unsigned i = 0; i < len; ++i) dst[i] = (char)sample(pos + i);
}

static void *consume(void *arg)
{
    (void)arg;
    /* Acquire only the loss counter first. The retained prefix must
     * already be visible, even before acquiring head in the usual loop. */
    while (__atomic_load_n(&ring.lost_writes, __ATOMIC_ACQUIRE)) sched_yield();
    assert(__atomic_load_n(&ring.head, __ATOMIC_RELAXED) == FULL);
    for (unsigned i = 0; i < FULL; ++i) assert(ring.data[i] == sample(i));

    unsigned pos = 0, tail = 0;
    while (pos < TOTAL) {
        unsigned head = __atomic_load_n(&ring.head, __ATOMIC_ACQUIRE);
        assert(head < AOS_LOG_DATA);
        if (head == tail) {
            sched_yield();
            continue;
        }
        /* Return space in fragments, including inside either record. */
        unsigned limit = 1 + pos % 113;
        while (tail != head && limit--) {
            assert(pos < TOTAL && ring.data[tail] == sample(pos));
            ++pos;
            tail = (tail + 1) % AOS_LOG_DATA;
        }
        __atomic_store_n(&ring.tail, tail, __ATOMIC_RELEASE);
    }
    return NULL;
}

int main(void)
{
    pthread_t reader;
    assert(!pthread_create(&reader, NULL, consume, NULL));
    char initial[FULL], peer[PEER], batch[BATCH];
    fill(initial, 0, FULL);
    fill(batch, FULL - 7, BATCH);
    assert(aos_log_ring_append(&ring, initial, FULL - 7) == FULL - 7);
    assert(aos_log_ring_append(&ring, batch, BATCH) == 7);
    for (unsigned i = 1; i < 32; ++i)
        assert(!aos_log_ring_write(&ring, "drop\n"));

    for (unsigned pos = FULL; pos < TOTAL; pos += PEER + BATCH) {
        fill(peer, pos, PEER);
        fill(batch, pos + PEER, BATCH);
        unsigned h = __atomic_load_n(&ring.head, __ATOMIC_RELAXED);
        for (;;) {
            unsigned t = __atomic_load_n(&ring.tail, __ATOMIC_ACQUIRE);
            if ((t > h ? t : t + AOS_LOG_DATA) - h > PEER + BATCH) break;
            sched_yield();
        }
#ifdef TEST_PAIR_SPACE
        uint32_t token;
        assert(start_pair(&ring, peer, &token));
#ifdef TEST_PAIR_SPAN
        char *out = decision_span(&ring, batch, token);
        for (unsigned i = 0; i < DECISIONS; ++i)
            out[i] = batch[HEADER_BYTES + i];
        assert(publish_span(&ring, batch, token));
#else
        assert(finish_pair(&ring, batch, token));
#endif
#else
        assert(aos_log_ring_append(&ring, peer, PEER) == PEER);
        assert(aos_log_ring_append(&ring, batch, BATCH) == BATCH);
#endif
    }
    assert(!pthread_join(reader, NULL));
    assert(ring.head == TOTAL % AOS_LOG_DATA && ring.head == ring.tail);
    assert(!ring.lost_writes);
    printf("PASS %u bytes, retained prefix, loss counter wrap, %u paired publications\n",
           TOTAL, PAIRS);
}
