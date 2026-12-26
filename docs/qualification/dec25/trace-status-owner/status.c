#define _POSIX_C_SOURCE 200809L
#include <stdio.h>
#include <time.h>
#include "tests/platform/log_serial_driver.c"

void log_serial_capture(char c) { (void)c; assert(0); }

static uint64_t now(void)
{
    struct timespec t;
    assert(clock_gettime(CLOCK_THREAD_CPUTIME_ID, &t) == 0);
    return (uint64_t)t.tv_sec * 1000000000u + t.tv_nsec;
}

int main(void)
{
    serial_pd_test_init();
    log_serial_driver_check_owners();
    sel4_msg_t req = {.opcode = MSG_SERIAL_STATUS, .length = 4}, rep;
    uint32_t (*volatile call)(sel4_badge_t, const sel4_msg_t *, sel4_msg_t *) =
        serial_pd_dispatch_one;
    uint64_t start = now();
    for (unsigned i = 0; i < 10000000; i++) {
        clients[0].rx_count = i;
        assert(call(SERIAL_TRANSFER_BADGE(2), &req, &rep) == SEL4_ERR_OK);
        assert(rep.length == 20 && data_rd32(rep.data, 8) == i);
    }
    printf("%llu\n", (unsigned long long)(now() - start));
}
