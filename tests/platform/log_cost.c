// SPDX-License-Identifier: BSD-2-Clause
// Paired host producer cost. A local consumer releases space immediately.
// Excludes target scheduling, notification, backpressure and serial costs.
#define _POSIX_C_SOURCE 200809L
#include <platform/log_ring.h>
#include <assert.h>
#include <stdio.h>
#include <time.h>
#include <inttypes.h>

#define N 100000u
static uint64_t now(void)
{
    struct timespec t;
    assert(clock_gettime(CLOCK_MONOTONIC, &t) == 0);
    return (uint64_t)t.tv_sec * UINT64_C(1000000000) + t.tv_nsec;
}

static uint64_t measure(unsigned mode)
{
    aos_log_ring_t ring = {.magic = AOS_LOG_MAGIC};
    volatile uint32_t count = 0;
    uint64_t start = now();
    for (unsigned i = 0; i < N; ++i) {
        count++;
        if (mode) {
            static const char record[] = "IPC allow id=01\n";
            uint32_t bytes = mode == 1 ? aos_log_ring_write(&ring, record) :
                aos_log_ring_append(&ring, record, sizeof(record)-1u);
            assert(bytes == 16);
            /* Make the payload observable even when the consumer is inlined. */
            __asm__ volatile("" : : "m"(ring) : "memory");
            __atomic_store_n(&ring.tail, ring.head, __ATOMIC_RELEASE);
        }
    }
    uint64_t elapsed = now() - start;
    assert(count == N && !ring.lost_writes);
    assert(!mode || ring.head == (16u * N) % AOS_LOG_DATA);
    return elapsed;
}

int main(void)
{
    for (int i = 0; i < 30; i++) {
        uint64_t sample[3];
        for (unsigned j = 0; j < 3; ++j) {
            unsigned mode = (i + j) % 3;
            sample[mode] = measure(mode);
        }
        printf("{\"pair\":%d,\"operations\":%u,\"counter_ns\":%" PRIu64
               ",\"counter_and_ring_ns\":%" PRIu64 ",\"counter_and_fixed_ns\":%" PRIu64 "}\n",
               i, N, sample[0], sample[1], sample[2]);
    }
    return 0;
}
