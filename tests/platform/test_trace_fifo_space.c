// SPDX-License-Identifier: BSD-2-Clause
// Built only against the isolated FIFO16 experiment by test-trace-{midfifo,fifo16}.
#include <assert.h>
#include <stdio.h>
#define AGENTOS_TEST_HOST 1
#define AGENTOS_LOG_RING_TEST 1
#include "services/serial-mux/serial_pd.c"

int main(void)
{
    static uint32_t regs[1024];
    uart_mmio_vaddr = (uintptr_t)regs;
    unsigned cases = 0;
    // With one writer, UART progress can only increase free space.
    // Cover every drain amount between two consecutive payload bytes.
    for (unsigned used = 0; used <= 16; ++used) {
        for (unsigned saved = 0; saved <= 15 && saved + used <= 16; ++saved) {
            for (unsigned drained = 0; drained <= used; ++drained) {
                unsigned occupancy = used - drained;
                unsigned credit = saved;
                uint32_t remaining = 3;
                regs[UART_FR/4] = occupancy == 16 ? UART_FR_TXFF :
                                  occupancy == 0 ? UART_FR_TXFE : 0;
                regs[UART_DR/4] = UINT32_MAX;
                bool accepted = pl011_payload((char)0xab, &remaining, &credit);
                assert(accepted == (occupancy < 16));
                if (accepted) {
                    assert(regs[UART_DR/4] == 0xab && remaining == 3);
                    assert(credit == (saved ? saved - 1 : occupancy ? 0 : 15));
                    assert(credit + occupancy + 1 <= 16);
                } else {
                    assert(!remaining && !credit && regs[UART_DR/4] == UINT32_MAX);
                }
                // A test-induced stall must override even unspent credits.
                force_full = true;
                remaining = 3;
                assert(!pl011_payload('!', &remaining, &credit));
                assert(!remaining && !credit);
                assert(regs[UART_DR/4] == (accepted ? 0xabu : UINT32_MAX));
                force_full = false;
                ++cases;
            }
        }
    }
    printf("PASS: %u FIFO space transitions and forced stalls\n", cases);
    return 0;
}
