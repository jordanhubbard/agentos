#include "log_serial_driver.h"
#include <assert.h>

#define serial_shmem_vaddr driver_serial_shmem_vaddr
#define SERIAL_PD_TEST_PUTC log_serial_capture
#include "../../services/serial-mux/serial_pd.c"

void log_serial_driver_port(uint32_t port)
{
    sel4_msg_t req = {.opcode = MSG_SERIAL_OPEN, .length = 4}, rep = {0};
    const sel4_badge_t owner = SERIAL_TRANSFER_BADGE(0);
    test_policy.clients = 1;
    data_wr32(req.data, 0, port);
    assert(serial_pd_dispatch_one(owner, &req, &rep) == SEL4_ERR_OK);
    assert(rep.length == 8 && data_rd32(rep.data, 4) == 0);
    req.opcode = MSG_SERIAL_WRITE;
    req.length = 8;
    data_wr32(req.data, 0, 0);
    data_wr32(req.data, 4, 2);
    assert(serial_pd_dispatch_one(owner, &req, &rep) == SEL4_ERR_OK);
    assert(rep.length == 8 && data_rd32(rep.data, 4) == 2);
    req.opcode = MSG_SERIAL_STATUS;
    req.length = 4;
    assert(serial_pd_dispatch_one(owner, &req, &rep) == SEL4_ERR_OK);
    assert(rep.length == 20 && data_rd32(rep.data, 12) == 2);
    req.opcode = MSG_SERIAL_CLOSE;
    assert(serial_pd_dispatch_one(owner, &req, &rep) == SEL4_ERR_OK);
}

void log_serial_driver_check_owners(void)
{
    const sel4_badge_t first = SERIAL_TRANSFER_BADGE(1), second = SERIAL_TRANSFER_BADGE(2);
    test_policy.clients = 6;
    const uint32_t ops[] = {MSG_SERIAL_READ, MSG_SERIAL_WRITE, MSG_SERIAL_CONFIGURE,
                           MSG_SERIAL_STATUS, MSG_SERIAL_CLOSE};
    const uint32_t lengths[] = {8, 8, 12, 4, 4};
    sel4_msg_t req = {.opcode = MSG_SERIAL_OPEN, .length = 4}, rep = {0};
    assert(serial_pd_dispatch_one(first, &req, &rep) == SEL4_ERR_OK);
    assert(data_rd32(rep.data, 4) == 0);
    for (unsigned i = 0; i < sizeof(ops) / sizeof(ops[0]); ++i) {
        req.opcode = ops[i];
        req.length = lengths[i];
        memset(&rep, 0xaa, sizeof(rep));
        assert(serial_pd_dispatch_one(second, &req, &rep) == SEL4_ERR_BAD_ARG);
        assert(rep.length == 4 && data_rd32(rep.data, 0) == SERIAL_ERR_BAD_SLOT);
        for (unsigned j = 4; j < sizeof(rep.data); j++) assert(rep.data[j] == 0);
        req.length--;
        assert(serial_pd_dispatch_one(first, &req, &rep) == SEL4_ERR_BAD_ARG);
        assert(rep.length == 0);
    }
    req.length = 4;
    assert(serial_pd_dispatch_one(first, &req, &rep) == SEL4_ERR_OK);
    req.opcode = MSG_SERIAL_OPEN;
    assert(serial_pd_dispatch_one(second, &req, &rep) == SEL4_ERR_OK);
    assert(data_rd32(rep.data, 4) == 0);
    req.opcode = MSG_SERIAL_STATUS;
    assert(serial_pd_dispatch_one(first, &req, &rep) == SEL4_ERR_BAD_ARG);
    assert(serial_pd_dispatch_one(second, &req, &rep) == SEL4_ERR_OK);
    assert(rep.length == 20 && data_rd32(rep.data, 4) == 115200u);
    /* Mutations must be visible on every authorized read, including
     * counter wrap. An intervening denial must not echo earlier data. */
    for (unsigned i = 0; i < 256; ++i) {
        clients[0].rx_count = UINT32_MAX - 127u + i;
        clients[0].tx_count = i * 0x01010101u;
        clients[0].err_flags = i;
        assert(serial_pd_dispatch_one(second, &req, &rep) == SEL4_ERR_OK);
        assert(rep.opcode == SEL4_ERR_OK && rep.length == 20);
        assert(data_rd32(rep.data, 0) == SERIAL_OK && data_rd32(rep.data, 4) == 115200u);
        assert(data_rd32(rep.data, 8) == clients[0].rx_count);
        assert(data_rd32(rep.data, 12) == clients[0].tx_count);
        assert(data_rd32(rep.data, 16) == i);
        for (unsigned j = 20; j < sizeof(rep.data); ++j) assert(!rep.data[j]);
        assert(serial_pd_dispatch_one(first, &req, &rep) == SEL4_ERR_BAD_ARG);
        assert(rep.length == 4 && data_rd32(rep.data, 0) == SERIAL_ERR_BAD_SLOT);
        for (unsigned j = 4; j < sizeof(rep.data); ++j) assert(!rep.data[j]);
    }
}

static uint32_t uart_regs[UART_FR / sizeof(uint32_t) + 1];

void log_serial_driver_full(int full)
{
    uart_regs[UART_FR / sizeof(uint32_t)] = full ? UART_FR_TXFF : 0;
}

void log_serial_driver_check_busy(uint32_t opcode, uint32_t length,
                                  const uint8_t data[48], uint32_t written)
{
    assert(opcode == SEL4_ERR_BUSY && length == 8);
    assert(data_rd32(data, 0) == SERIAL_ERR_UNAVAILABLE);
    assert(data_rd32(data, 4) == written);
}

void log_serial_driver_init(uint8_t *shared)
{
    serial_pd_test_init();
    uart_mmio_vaddr = (uintptr_t)uart_regs;
    log_serial_driver_full(0);
    serial_shmem_vaddr = (uintptr_t)shared;
    /* Substitute the UART flags and byte sink. Keep the bounded polling loop. */
    hw_ready = true;
}

/* Reserve through distinct endpoint identities. Before the first call no collector is configured
 * in this bridge, so the final two slots are for the root channel. */
void log_serial_driver_reserve(unsigned index)
{
    assert(index < SERIAL_MAX_CLIENTS);
    sel4_badge_t badge = 0;
    if (index < SERIAL_MAX_CLIENTS - SERIAL_SLOTS_PER_OWNER) {
        test_policy.clients |= UINT64_C(1) << (index + 1);
        badge = SERIAL_TRANSFER_BADGE(index + 1);
    }
    sel4_msg_t req = {.opcode = MSG_SERIAL_OPEN, .length = 4}, rep = {0};
    assert(serial_pd_dispatch_one(badge, &req, &rep) == SEL4_ERR_OK);
    assert(rep.length == 8 && data_rd32(rep.data, 4) == index);
}

uint32_t log_serial_driver_call(uint32_t opcode, uint32_t length,
                               const uint8_t data[48],
                               uint32_t *reply_length, uint8_t reply_data[48])
{
    sel4_msg_t req = {0}, rep = {0};
    req.opcode = opcode;
    req.length = length;
    memcpy(req.data, data, sizeof(req.data));
    test_policy.clients |= 1;
    test_policy.collector_badge = SERIAL_TRANSFER_BADGE(0);
    uint32_t rc = serial_pd_dispatch_one(test_policy.collector_badge, &req, &rep);
    *reply_length = rep.length;
    memcpy(reply_data, rep.data, sizeof(rep.data));
    return rc;
}
