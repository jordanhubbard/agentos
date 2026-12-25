// SPDX-License-Identifier: BSD-2-Clause
#include <platform/log_ring.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void compare(uint32_t head, uint32_t tail, const char *record)
{
    aos_log_ring_t a = {.magic = AOS_LOG_MAGIC, .head = head, .tail = tail,
                        .lost_writes = UINT32_MAX};
    memset(a.data, 0x55, sizeof a.data);
    aos_log_ring_t b = a;
    uint32_t first = aos_log_ring_append(&a, record, 19);
    uint32_t second = aos_log_ring_append19(&b, record);
    assert(first == second && !memcmp(&a, &b, sizeof a));
}

int main(void)
{
    unsigned count = 0;
    for (unsigned offset = 0; offset < 2; ++offset) {
        char *storage = malloc(19 + offset);
        assert(storage);
        char *p = storage + offset;
        memcpy(p, "peer 100 status ok\n", 19);
        for (unsigned h = 0; h < AOS_LOG_DATA; ++h) {
            for (unsigned gap = 0; gap <= 21; ++gap) {
                compare(h, (h + gap) % AOS_LOG_DATA, p);
                ++count;
            }
        }
        compare(AOS_LOG_DATA, AOS_LOG_DATA, p);
        compare(0, UINT32_MAX, p);
        compare(UINT32_MAX, 0, p);
        count += 3;
        free(storage);
    }
    assert(count == 179526);
    printf("%u complete ring comparisons passed\n", count);
}
