// SPDX-License-Identifier: BSD-2-Clause
#include "pair_space.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void compare(unsigned head, unsigned free_bytes, unsigned advance, unsigned offset) {
    aos_log_ring_t a, b;
    _Alignas(2) char storage[DIRECT_BYTES + 1];
    char *event = storage + offset;
    char line[BATCH_BYTES];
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
#ifdef TEST_PAIR_SPAN
    char scratch[BATCH_BYTES];
    memcpy(scratch, line, sizeof(line));
    memset(scratch + HEADER_BYTES, 0, DECISIONS);
    char *out = decision_span(&a, scratch, token);
    assert(out == (token ? (char *)a.data + token : scratch) + HEADER_BYTES);
    for (unsigned k = 0; k < DECISIONS; ++k) {
        out[k] = line[HEADER_BYTES + k];
        assert(__atomic_load_n(&a.head, __ATOMIC_ACQUIRE) == b.head);
    }
    ok = publish_span(&a, scratch, token);
#else
    ok = finish_pair(&a, line, token);
#endif
    assert(ok == (aos_log_ring_append(&b, line, BATCH_BYTES) == BATCH_BYTES));
    assert(!memcmp(&a, &b, sizeof(a)));
}

int main(void) {
    unsigned sizes[] = {0, 18, 19, 20, 93, 94, 95, AOS_LOG_DATA - 1};
    for (unsigned i = 0; i < AOS_LOG_DATA; ++i)
        for (unsigned k = 0; k < sizeof(sizes) / sizeof(*sizes); ++k)
            for (unsigned j = 0; j < 4; ++j)
                for (unsigned offset = 0; offset < 2; ++offset)
                    compare(i, sizes[k], j, offset);
    puts("PASS 4080 offsets, 8 capacities, both source parities, independent releases and consumer progress");
}
