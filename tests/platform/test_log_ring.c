#include <platform/log_ring.h>
#include <assert.h>
#include <string.h>
#include <stdio.h>
#include <stdlib.h>
static struct { uint64_t before; aos_log_ring_t ring; uint64_t after; } memory;

static void compare_boundaries(void)
{
    char text[AOS_LOG_DATA + 1];
    for (unsigned i = 0; i < AOS_LOG_DATA; ++i) text[i] = 'A' + i % 26;
    for (uint32_t offset = 0; offset < AOS_LOG_DATA; ++offset) {
        const uint32_t lengths[] = {0, 1, 15, 16, 17, 18, 19, 20, 21, 22,
            23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 75, AOS_LOG_DATA - offset, AOS_LOG_DATA};
        for (unsigned i = 0; i < sizeof(lengths) / sizeof(lengths[0]); ++i) {
            uint32_t len = lengths[i];
            text[len] = 0;
            const uint32_t gaps[] = {0, 1, len, len + 1, len + 2, AOS_LOG_DATA - 1};
            for (unsigned j = 0; j < sizeof(gaps) / sizeof(gaps[0]); ++j) {
                aos_log_ring_t expected = {.magic = AOS_LOG_MAGIC, .head = offset,
                    .tail = (offset + gaps[j]) % AOS_LOG_DATA, .lost_writes = UINT32_MAX};
                memset(expected.data, 0x55, sizeof(expected.data));
                aos_log_ring_t actual = expected;
                aos_log_ring_t fixed = expected;
                uint32_t n = 0;
                while (text[n]) {
                    uint32_t next = (expected.head + 1) % AOS_LOG_DATA;
                    if (next == expected.tail) break;
                    expected.data[expected.head] = text[n++];
                    expected.head = next;
                }
                if (text[n]) expected.lost_writes++;
                assert(aos_log_ring_write(&actual, text) == n);
                assert(!memcmp(&expected, &actual, sizeof(actual)));
                assert(aos_log_ring_append(&fixed, text, len) == n);
                assert(!memcmp(&expected, &fixed, sizeof(fixed)));
            }
            text[len] = 'A' + len % 26;
        }
    }
}

/* Use literal sizes at the call sites so optimized builds take the
 * constant-size path. No terminator or spare byte at the source end. */
static void compare_fixed(uint32_t len)
{
    /* Exercise every source alignment modulo eight against every
     * destination cursor, including differing source and ring parity. */
    for (unsigned shift = 0; shift < 8; ++shift) {
        char *allocation = malloc(len + shift);
        assert(allocation);
        char *src = allocation + shift;
        for (uint32_t i = 0; i < len; ++i)
            src[i] = (char)(1 + (i * 73u + shift * 31u) % 255u);
        for (uint32_t h = 0; h < AOS_LOG_DATA; ++h) {
            /* Every partial prefix must survive, including at page wrap. */
            for (uint32_t j = 0; j <= len + 1; ++j) {
                uint32_t space = j <= len ? j : AOS_LOG_DATA - 1;
                aos_log_ring_t expected = {.magic = AOS_LOG_MAGIC, .head = h,
                    .tail = (h + space + 1) % AOS_LOG_DATA, .lost_writes = UINT32_MAX};
                memset(expected.data, 0xaa, sizeof(expected.data));
                aos_log_ring_t actual = expected;
                uint32_t n = space < len ? space : len;
                for (uint32_t i = 0; i < n; ++i)
                    expected.data[(h + i) % AOS_LOG_DATA] = (uint8_t)src[i];
                expected.head = (h + n) % AOS_LOG_DATA;
                if (n != len) ++expected.lost_writes;
                uint32_t wrote = len == 19 ? aos_log_ring_append(&actual, src, 19) :
                                 len == 32 ? aos_log_ring_append(&actual, src, 32) :
                                             aos_log_ring_append(&actual, src, 75);
                assert(wrote == n && !memcmp(&actual, &expected, sizeof(actual)));
            }
        }
        free(allocation);
    }
}

int main(void)
{
    compare_fixed(19);
#ifdef COUNT_DIRECT_WORDS
    /* Eight source alignments and two sufficient capacities at each
     * contiguous destination, including an exact fit at the page end. */
    assert(word_copies == 8u * (AOS_LOG_DATA - 19u + 1u) * 2u);
    printf("PASS %u aligned direct writes\n", word_copies);
#endif
    compare_fixed(32);
#ifdef COUNT_CARRY
    word_copies = 0;
#endif
    compare_fixed(75);
#ifdef COUNT_CARRY
    assert(word_copies == 8u * (AOS_LOG_DATA - 75u + 1u) * 2u);
    printf("PASS %u aligned batch writes\n", word_copies);
#endif
    compare_boundaries();
    memory.before = memory.after = UINT64_C(0x1122334455667788);
    aos_log_ring_t *r = &memory.ring;
    r->magic = AOS_LOG_MAGIC;
    assert(aos_log_ring_write(r, "abc") == 3);
    assert(r->head == 3 && !memcmp(r->data, "abc", 3));
    r->head = r->tail = AOS_LOG_DATA - 2;
    assert(aos_log_ring_write(r, "wrap") == 4);
    assert(r->head == 2 && r->data[AOS_LOG_DATA - 2] == 'w' &&
           r->data[AOS_LOG_DATA - 1] == 'r' && r->data[0] == 'a' && r->data[1] == 'p');
    assert(r->lost_writes == 0);
    r->tail = 3;
    assert(aos_log_ring_write(r, "full") == 0 && r->head == 2);
    r->tail = 5;
    assert(aos_log_ring_write(r, "part") == 2 && r->head == 4);
    assert(r->lost_writes == 2);
    assert(r->data[2] == 'p' && r->data[3] == 'a');
    aos_log_ring_t saved = *r;
    r->head = UINT32_MAX;
    assert(aos_log_ring_write(r, "invalid") == 0 && r->head == UINT32_MAX);
    assert(!memcmp(r->data, saved.data, AOS_LOG_DATA));
    r->head = 4; r->tail = AOS_LOG_DATA;
    assert(aos_log_ring_write(r, "invalid") == 0 && r->tail == AOS_LOG_DATA);
    r->head = r->tail = 0;
    char long_message[AOS_LOG_DATA + 10]; memset(long_message, 'z', sizeof(long_message));
    assert(aos_log_ring_write(r, long_message) == AOS_LOG_DATA - 1);
    assert(r->head == AOS_LOG_DATA - 1 && r->tail == 0);
    assert(r->lost_writes == 5);
    for (unsigned i = 0; i < 10000; i++) assert(!aos_log_ring_write(r, "held"));
    assert(r->lost_writes == 10005 && r->tail == 0);
    r->lost_writes = UINT32_MAX;
    assert(!aos_log_ring_write(r, "wrap") && !r->lost_writes);
    r->tail = r->head;
    assert(aos_log_ring_write(r, "resumed") == 7 && !r->lost_writes);
    saved = *r;
    r->tail = UINT32_MAX;
    assert(!aos_log_ring_append(r, "invalid", 7) && r->lost_writes == 1);
    r->head = UINT32_MAX;
    r->tail = 0;
    assert(!aos_log_ring_append(r, "invalid", 7) && r->lost_writes == 2);
    assert(!memcmp(r->data, saved.data, AOS_LOG_DATA));
    assert(memory.before == UINT64_C(0x1122334455667788) && memory.after == memory.before);
    puts("PASS: log producer exact bytes, wrap, full/partial drop, invalid cursors, bounded scan");
}
