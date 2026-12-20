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

static uint64_t measure(int trace)
{
    aos_log_ring_t ring = {.magic = AOS_LOG_MAGIC};
    volatile uint32_t count = 0;
    uint64_t start = now();
    for (unsigned i = 0; i < N; ++i) {
        count++;
        if (trace) {
            assert(aos_log_ring_write(&ring, "IPC allow id=01\n") == 16);
            __atomic_store_n(&ring.tail, ring.head, __ATOMIC_RELEASE);
        }
    }
    uint64_t elapsed = now() - start;
    assert(count == N && !ring.lost_writes);
    assert(!trace || ring.head == (16u * N) % AOS_LOG_DATA);
    return elapsed;
}

int main(void)
{
    for (int i = 0; i < 30; i++) {
        uint64_t sample[2];
        sample[i % 2] = measure(i % 2);
        sample[1 - i % 2] = measure(1 - i % 2);
        printf("{\"pair\":%d,\"operations\":%u,\"counter_ns\":%" PRIu64
               ",\"counter_and_ring_ns\":%" PRIu64 "}\n", i, N, sample[0], sample[1]);
    }
    return 0;
}
