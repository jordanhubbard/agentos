// SPDX-License-Identifier: BSD-2-Clause
// Fixed-length trace append under four cursor conditions, without IPC.
#define _POSIX_C_SOURCE 200809L
#include <platform/log_ring.h>
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <time.h>

enum { OPERATIONS = 100000, CASES = 8 };

static uint64_t now(void)
{
    struct timespec t;
    assert(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
    return (uint64_t)t.tv_sec * UINT64_C(1000000000) + t.tv_nsec;
}

static void measure(unsigned round, unsigned mode)
{
    const unsigned len = (mode & 1) ? 75 : 19;
    const unsigned wrap = (mode >> 1) & 1;
    const unsigned partial = mode >> 2;
    const unsigned keep = partial ? len - 1 : len;
    char text[75];
    for (unsigned i = 0; i < len; ++i) text[i] = (char)('!' + i);
    aos_log_ring_t ring = {.magic = AOS_LOG_MAGIC};
    uint32_t total = 0;
    uint64_t start = now();
    for (unsigned i = 0; i < OPERATIONS; ++i) {
        unsigned head = wrap ? AOS_LOG_DATA - 1 - i % (keep - 1) : i % 256;
        ring.head = head;
        ring.tail = partial ? (head + keep + 1) % AOS_LOG_DATA : head;
        total += len == 19 ? aos_log_ring_append(&ring, text, 19)
                           : aos_log_ring_append(&ring, text, 75);
        // Make every payload observable before recycling its private page.
        __asm__ volatile("" : : "m"(ring) : "memory");
    }
    uint64_t elapsed = now() - start;
    assert(total == OPERATIONS * keep && ring.lost_writes == partial * OPERATIONS);
    unsigned last = OPERATIONS - 1;
    unsigned head = wrap ? AOS_LOG_DATA - 1 - last % (keep - 1) : last % 256;
    assert(ring.head == (head + keep) % AOS_LOG_DATA);
    for (unsigned i = 0; i < keep; ++i)
        assert(ring.data[(head + i) % AOS_LOG_DATA] == (uint8_t)text[i]);
    printf("{\"round\":%u,\"length\":%u,\"wrap\":%u,\"partial\":%u,"
           "\"operations\":%u,\"elapsed_ns\":%" PRIu64 "}\n",
           round, len, wrap, partial, OPERATIONS, elapsed);
}

int main(void)
{
    for (unsigned i = 0; i < 32; ++i)
        for (unsigned j = 0; j < CASES; ++j)
            measure(i, (i + j) % CASES);
}
