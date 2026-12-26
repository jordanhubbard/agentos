// SPDX-License-Identifier: BSD-2-Clause
#include <assert.h>
#include <stdio.h>
#include <string.h>
#include <platform/log_ring.h>

int main(void)
{
    char record[75] = "batch 100 ";
    for (unsigned i = 0; i < 64; i++)
        record[10+i] = (100+i) % 16 ? 'A' : 'D';
    record[74] = '\n';
    unsigned reserved = 0, fallback = 0;
    aos_log_ring_t ring, reference;
    for (uint32_t h = 0; h < AOS_LOG_DATA; h++) {
        for (unsigned i = 0; i <= 77; i++) {
            unsigned space = i == 77 ? AOS_LOG_DATA-1 : i;
            for (unsigned drain = 0; drain <= 1; drain++) {
                memset(&ring, 0xa5, sizeof ring);
                ring.magic = AOS_LOG_MAGIC;
                ring.head = h;
                ring.tail = (h+space+1) % AOS_LOG_DATA;
                ring.lost_writes = UINT32_MAX;
                reference = ring;
                uint32_t next = UINT32_MAX;
                char *p = aos_log_reserve(&ring, sizeof record, &next);
                assert(!memcmp(&ring, &reference, sizeof ring));
                assert(!!p == (space >= sizeof record && h <= AOS_LOG_DATA-sizeof record));
                if (p) {
                    assert(p == (char *)&ring.data[h]);
                    memcpy(p, record, 10);
                } else {
                    assert(next == UINT32_MAX);
                }
                if (drain) reference.tail = ring.tail = h;
                unsigned n = aos_log_ring_append(&reference, record, sizeof record);
                if (p) {
                    memcpy(p+10, record+10, sizeof record-10);
                    assert(__atomic_load_n(&ring.head, __ATOMIC_ACQUIRE) == h);
                    assert(n == sizeof record);
                    aos_log_commit(&ring, next);
                    reserved++;
                } else {
                    assert(aos_log_ring_append(&ring, record, sizeof record) == n);
                    fallback++;
                }
                assert(!memcmp(&ring, &reference, sizeof ring));
            }
        }
    }
    for (unsigned i = 0; i < 3; i++) {
        ring.magic = i ? AOS_LOG_MAGIC : 0;
        ring.head = i == 1 ? UINT32_MAX : 0;
        ring.tail = i == 2 ? AOS_LOG_DATA : 0;
        reference = ring;
        uint32_t next = UINT32_MAX;
        assert(!aos_log_reserve(&ring, sizeof record, &next));
        assert(!memcmp(&ring, &reference, sizeof ring) && next == UINT32_MAX);
    }
    printf("PASS reserved=%u fallback=%u invalid=3\n", reserved, fallback);
}
