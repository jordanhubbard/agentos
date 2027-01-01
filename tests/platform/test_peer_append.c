// SPDX-License-Identifier: BSD-2-Clause
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include "peer_append.h"
#include <contracts/child_spawn_contract.h>

/* Model just the paired producer's cursor under complete drains. */
static void paired_positions(void)
{
    aos_log_ring_t ring = {.magic = AOS_LOG_MAGIC};
    assert(aos_log_ring_write(&ring, AOS_CHILD_COLLECTOR_READY) == 25);
    ring.tail = ring.head;
    unsigned count[5] = {0};
    for (unsigned gen = 1; gen <= 100; ++gen) {
        char event[20], batch[10 + AOS_CHILD_BATCH_SIZE + 2];
        assert(snprintf(event, sizeof(event), "peer %03u status ok\n", gen) == 19);
        assert(snprintf(batch, sizeof(batch), "batch %03u ", gen) == 10);
        for (unsigned i = 0; i < AOS_CHILD_BATCH_SIZE; ++i)
            batch[10 + i] = (i + gen) % 16 ? 'A' : 'D';
        batch[10 + AOS_CHILD_BATCH_SIZE] = '\n';
        uint32_t start = ring.head;
        ++count[start > AOS_LOG_DATA - 19 ? 4 : (0u - start) & 3u];
        assert(peer_append(&ring, event) == 19);
        assert(aos_log_ring_append(&ring, batch, sizeof(batch) - 1) == 75);
        for (unsigned i = 0; i < 94; ++i)
            assert(ring.data[(start + i) % AOS_LOG_DATA] ==
                   (uint8_t)(i < 19 ? event[i] : batch[i - 19]));
        assert(ring.head == (start + 94) % AOS_LOG_DATA && !ring.lost_writes);
        ring.tail = ring.head;
    }
    printf("modeled prefixes 0/1/2/3/wrap = %u/%u/%u/%u/%u\n",
           count[0], count[1], count[2], count[3], count[4]);
    assert(!count[0] && count[1] == 49 && !count[2] && count[3] == 50 && count[4] == 1);
}

static void compare(uint32_t head, uint32_t tail, unsigned shift)
{
    aos_log_ring_t a, b;
    memset(&a, 0xa5, sizeof(a));
    a.magic = AOS_LOG_MAGIC;
    a.head = head;
    a.tail = tail;
    a.lost_writes = UINT32_MAX;
    b = a;
    _Alignas(8) char src[19 + 7];
    char *s = src + shift;
    for (unsigned i = 0; i < 19; ++i)
        s[i] = (char)(1 + ((head + tail + shift + i) % 251u));
    assert(peer_append(&a, s) == aos_log_ring_append(&b, s, 19));
    assert(!memcmp(&a, &b, sizeof(a)));
}

int main(void)
{
    paired_positions();
    for (uint32_t head = 0; head < AOS_LOG_DATA; ++head) {
        for (unsigned shift = 0; shift < 8; ++shift) {
            compare(head, head, shift);
            for (unsigned room = 0; room <= 19; ++room)
                compare(head, (head + room + 1) % AOS_LOG_DATA, shift);
        }
    }
    compare(UINT32_MAX, 0, 0);
    compare(0, AOS_LOG_DATA, 7);
    aos_log_ring_t bad = {0};
    assert(!peer_append(&bad, "peer 100 status ok\n"));
    assert(!peer_append(NULL, "peer 100 status ok\n"));
    bad.magic = AOS_LOG_MAGIC;
    assert(!peer_append(&bad, NULL));
    puts("PASS peer append: 4080 positions x 8 alignments x 21 capacities");
}
