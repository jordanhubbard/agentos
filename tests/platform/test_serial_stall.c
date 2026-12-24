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
static const sel4_badge_t owner = 0;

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

static void check_transfer_pages(void)
{
    static uint8_t pages[3][SERIAL_TRANSFER_PAGE];
    serial_pd_test_init();
    uart_mmio_vaddr = (uintptr_t)regs;
    serial_shmem_vaddr = (uintptr_t)pages;
    test_transfer_mask = 3;
    uint32_t index;
    assert(!transfer_index(SERIAL_TRANSFER_BADGE(63), &index));
    test_transfer_mask |= UINT64_C(1) << 63;
    assert(transfer_index(SERIAL_TRANSFER_BADGE(63), &index) && index == 64);
    test_transfer_mask = 3;
    hw_ready = true;
    regs[UART_FR/4] = UART_FR_RXFE;
    const uint64_t first = SERIAL_TRANSFER_BADGE(0), next = SERIAL_TRANSFER_BADGE(1);
    uint64_t bad[] = {1, first | 1, first ^ (UINT64_C(1) << 48),
                      SERIAL_TRANSFER_BADGE(2), SERIAL_TRANSFER_BADGE(64), UINT64_MAX};
    req = (sel4_msg_t){.opcode = MSG_SERIAL_OPEN, .length = 4};
    for (size_t i = 0; i < sizeof(bad)/sizeof(bad[0]); ++i) {
        assert(serial_pd_dispatch_one(bad[i], &req, &rep) == SEL4_ERR_BAD_ARG);
        assert(rep.length == 0 && !clients[0].open);
    }
    for (unsigned i = 1; i <= 2; ++i) {
        uint64_t badge = i == 1 ? first : next;
        assert(serial_pd_dispatch_one(badge, &req, &rep) == SEL4_ERR_OK);
        receipt(SERIAL_OK, 0);
        req.opcode = MSG_SERIAL_WRITE;
        req.length = 8;
        data_wr32(req.data, 4, 1);
        pages[0][0] = 'R';
        pages[1][0] = 'A';
        pages[2][0] = 'B';
        assert(serial_pd_dispatch_one(badge, &req, &rep) == SEL4_ERR_OK);
        assert(regs[UART_DR/4] == pages[i][0]);
        rx_push(&clients[0].rx, 'X');
        req.opcode = MSG_SERIAL_READ;
        assert(serial_pd_dispatch_one(badge == first ? next : first, &req, &rep) == SEL4_ERR_BAD_ARG);
        assert(serial_pd_dispatch_one(badge, &req, &rep) == SEL4_ERR_OK);
        receipt(SERIAL_OK, 1);
        assert(pages[0][0] == 'R' && pages[i][0] == 'X' && pages[3-i][0] == (i == 1 ? 'B' : 'A'));
        req.opcode = MSG_SERIAL_CLOSE;
        req.length = 4;
        assert(serial_pd_dispatch_one(badge, &req, &rep) == SEL4_ERR_OK);
        req.opcode = MSG_SERIAL_OPEN;
    }
    puts("PASS: PL011 caller-private TX/RX, invalid badges and slot reuse");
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
    check_transfer_pages();
    puts("PASS: PL011 busy rollback, owner denial, prefix accounting, stall and reuse");
}
