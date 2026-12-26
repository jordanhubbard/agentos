// SPDX-License-Identifier: BSD-2-Clause
// Standalone host measurement using the repository's serial dispatcher test.
#define _POSIX_C_SOURCE 200809L
#define main serial_host_suite
#include "tests/platform/test_log_serial.c"
#undef main
#include <time.h>

static uint64_t monotonic_ns(void)
{
    struct timespec t;
    assert(clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t) == 0);
    return (uint64_t)t.tv_sec * UINT64_C(1000000000) + t.tv_nsec;
}

#define CLIENT "guest_vmm_primary"
#define TAG "\033[36m[" CLIENT "]\033[0m "
#define SINGLE "peer 001 status ok"
#define GROUP "AAAAAAAAAAAAAAAD"
#define BATCH "batch 001 " GROUP GROUP GROUP GROUP

static void send_pairs(unsigned count)
{
    static const char expected[] = TAG SINGLE "\n" TAG BATCH "\n";
    write_calls = 0;
    for (unsigned i = 0; i < count; ++i) {
        output_len = 0;
        append_ring(0, SINGLE "\n" BATCH "\n");
        assert(flush_ring(0, 14) == SEL4_ERR_OK);
        assert(output_len == sizeof(expected) - 1);
        assert(memcmp(output, expected, output_len) == 0);
    }
    assert(!unconfirmed && write_calls == 2 * count);
}

int main(void)
{
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    assert(serial_ready && serial_slot == 1);
    send_pairs(1000);
    uint64_t start = monotonic_ns();
    send_pairs(250000);
    printf("%llu\n", (unsigned long long)(monotonic_ns() - start));
    return 0;
}
