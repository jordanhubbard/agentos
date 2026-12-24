// SPDX-License-Identifier: BSD-2-Clause
// Real serial dispatcher with a register page and the QEMU TX-full injection.
#include <assert.h>
#include <stdio.h>
#define AGENTOS_TEST_HOST 1
#define AGENTOS_LOG_RING_TEST 1
#include "../../services/serial-mux/serial_pd.c"

static uint32_t regs[1024];
static uint8_t page[4096];
static sel4_msg_t req, rep;
static const sel4_badge_t owner = 1ull << 32;

static uint32_t dispatch(uint32_t op, uint32_t length, uint32_t value)
{
    req.opcode = op;
    req.length = length;
    data_wr32(req.data, 4, value);
    return serial_pd_dispatch_one(owner, &req, &rep);
}

static void receipt(uint32_t code, uint32_t written)
{
    assert(rep.length == 8 && data_rd32(rep.data, 0) == code);
    assert(data_rd32(rep.data, 4) == written);
    for (unsigned i = 8; i < sizeof(rep.data); i++) assert(!rep.data[i]);
}

int main(void)
{
    serial_pd_test_init();
    uart_mmio_vaddr = (uintptr_t)regs;
    serial_shmem_vaddr = (uintptr_t)page;
    regs[UART_CR/4] = 0x123;
    regs[UART_FR/4] = UART_FR_BUSY;
    assert(!pl011_init() && regs[UART_CR/4] == 0x123 && !regs[UART_IBRD/4]);
    assert(dispatch(MSG_SERIAL_OPEN, 4, 0) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 0);
    assert(dispatch(MSG_SERIAL_WRITE, 8, 3) == SEL4_ERR_BUSY);
    receipt(SERIAL_ERR_UNAVAILABLE, 0);
    regs[UART_FR/4] = UART_FR_RXFE;
    hw_ready = pl011_init();
    assert(hw_ready && regs[UART_IBRD/4] == 13);
    serial_shmem_vaddr = 0;
    assert(dispatch(MSG_SERIAL_WRITE, 8, 3) == SEL4_ERR_BUSY);
    receipt(SERIAL_ERR_UNAVAILABLE, 0);
    serial_shmem_vaddr = (uintptr_t)page;
    memcpy(page, "TX!", 3);
    assert(serial_pd_dispatch_one(owner + 1, &req, &rep) == SEL4_ERR_BAD_ARG);
    assert(!regs[UART_DR/4] && rep.length == 4 && !clients[0].tx_count);
    assert(dispatch(MSG_SERIAL_WRITE, 8, 3) == SEL4_ERR_BUSY);
    receipt(SERIAL_ERR_UNAVAILABLE, 2);
    assert(regs[UART_DR/4] == 'X' && !force_full);
    regs[UART_FR/4] |= UART_FR_TXFF;
    assert(dispatch(MSG_SERIAL_WRITE, 8, 3) == SEL4_ERR_BUSY);
    receipt(SERIAL_ERR_UNAVAILABLE, 0);
    assert(regs[UART_DR/4] == 'X');
    regs[UART_FR/4] = UART_FR_RXFE;
    assert(dispatch(MSG_SERIAL_WRITE, 8, 2) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 2);
    assert(dispatch(MSG_SERIAL_STATUS, 4, 0) == SEL4_ERR_OK);
    assert(data_rd32(rep.data, 12) == 4 && data_rd32(rep.data, 16) == SERIAL_ERR_TX_STALLED);
    const uint32_t saved = regs[UART_CR/4];
    regs[UART_FR/4] |= UART_FR_BUSY;
    data_wr32(req.data, 8, 7);
    assert(dispatch(MSG_SERIAL_CONFIGURE, 12, 9600) == SEL4_ERR_BUSY);
    assert(regs[UART_CR/4] == saved && regs[UART_IBRD/4] == 13);
    assert(clients[0].baud == 115200 && !clients[0].flags);
    regs[UART_FR/4] = UART_FR_RXFE;
    assert(dispatch(MSG_SERIAL_CONFIGURE, 12, 9600) == SEL4_ERR_OK);
    assert(regs[UART_IBRD/4] == 156 && clients[0].baud == 9600 && clients[0].flags == 7);
    assert(dispatch(MSG_SERIAL_CLOSE, 4, 0) == SEL4_ERR_OK);
    data_wr32(req.data, 0, 1); // virtual port with a banner
    assert(dispatch(MSG_SERIAL_OPEN, 4, 0) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 0);
    data_wr32(req.data, 0, 0);
    assert(!clients[0].err_flags && !clients[0].tx_count);
    regs[UART_FR/4] |= UART_FR_TXFF;
    assert(dispatch(MSG_SERIAL_WRITE, 8, 2) == SEL4_ERR_BUSY);
    receipt(SERIAL_ERR_UNAVAILABLE, 0);
    puts("PASS: PL011 busy rollback, owner denial, prefix accounting, stall and reuse");
}
