// SPDX-License-Identifier: BSD-2-Clause
// One PL011 handed over by the loader. No debug writes after handoff.
#include <microkit.h>
#include <platform/arm_port.h>
#include "primary.h"

#if defined(CONFIG_PRINTING) || defined(CONFIG_DEBUG_BUILD) || !defined(CONFIG_KERNEL_MCS)
#error primary UART requires a non-printing release MCS profile
#endif

#define REG(off) (*(volatile uint32_t *)(0x5000000u + (off)))
enum { DR=0, ECR=4, FR=0x18, IBRD=0x24, FBRD=0x28, LCRH=0x2c,
       CR=0x30, IMSC=0x38, ICR=0x44, DMACR=0x48,
       BUSY=8, RXFE=16, TXFF=32, DIV64=(UART_HZ*4u+57600u)/115200u };

void notified(microkit_channel ch) { (void)ch; }

void init(void)
{
    arm_port_t *back = (arm_port_t *)0x5001000u;
    serial_queue_handle_t rx = arm_fifo(&back->rx), tx = arm_fifo(&back->tx);
    REG(IMSC) = 0;
    REG(DMACR) = 0;
    while (REG(FR) & BUSY) {}
    REG(CR) = 0;
    REG(LCRH) = 0; // disable FIFO
    REG(ECR) = 0;
    REG(ICR) = 0x7ff;
    REG(IBRD) = DIV64 / 64;
    REG(FBRD) = DIV64 % 64;
    REG(LCRH) = 0x70; // 8N1, FIFO enabled
    REG(CR) = 0x301;
    // Refuse residual input visible after reset. Do not attempt to resynchronize.
    if (!(REG(FR) & RXFE)) return;
    for (const char *p = PRIMARY_READY; *p; p++) {
        while (REG(FR) & TXFF) {}
        REG(DR) = (uint8_t)*p;
    }
    for (;;) {
        uint32_t flags = REG(FR);
        if (!(flags & RXFE) && !serial_queue_full(&rx, rx.queue->tail)) {
            uint32_t data = REG(DR);
            if (data & 0xf00) return;
            serial_enqueue(&rx, (char)data);
        }
        char c;
        if (!(flags & TXFF) && !serial_dequeue(&tx, &c)) REG(DR) = (uint8_t)c;
    }
}
