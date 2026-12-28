// SPDX-License-Identifier: BSD-2-Clause
#include "pair_space.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void compare(unsigned head, unsigned free_bytes, unsigned advance) {
    aos_log_ring_t a, b;
    char event[DIRECT_BYTES], line[BATCH_BYTES];
    for (unsigned i = 0; i < DIRECT_BYTES; ++i) event[i] = 'a' + i;
    for (unsigned i = 0; i < BATCH_BYTES; ++i) line[i] = '0' + i;
    memset(&a, 0x5a, sizeof(a));
    a.magic = AOS_LOG_MAGIC;
    a.lost_writes = UINT32_MAX;
    a.head = head;
    a.tail = (head + free_bytes + 1) % AOS_LOG_DATA;
    b = a;
    uint32_t token = UINT32_MAX;
    int ok = start_pair(&a, event, &token);
    assert(ok == (aos_log_ring_append(&b, event, DIRECT_BYTES) == DIRECT_BYTES));
    assert(!memcmp(&a, &b, sizeof(a)));
    assert(token == (free_bytes >= PAIR_BYTES && head <= AOS_LOG_DATA - PAIR_BYTES
                      ? head + DIRECT_BYTES : 0));
    if (!ok) return;
    if (advance == 1) a.tail = b.tail = (b.tail + 1) % AOS_LOG_DATA;
    if (advance == 2) a.tail = b.tail = head;
    if (advance == 3) a.tail = b.tail = b.head;
    ok = finish_pair(&a, line, token);
    assert(ok == (aos_log_ring_append(&b, line, BATCH_BYTES) == BATCH_BYTES));
    assert(!memcmp(&a, &b, sizeof(a)));
}

int main(void) {
    unsigned sizes[] = {0, 18, 19, 20, 93, 94, 95, AOS_LOG_DATA - 1};
    for (unsigned i = 0; i < AOS_LOG_DATA; ++i)
        for (unsigned k = 0; k < sizeof(sizes) / sizeof(*sizes); ++k)
            for (unsigned j = 0; j < 4; ++j)
                compare(i, sizes[k], j);
    puts("PASS 4080 offsets, 8 capacities, independent releases and consumer progress");
}
