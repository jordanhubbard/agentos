// SPDX-License-Identifier: BSD-2-Clause
// Real serial dispatcher with a register page and the QEMU TX-full injection.
#include <assert.h>
#include <stdio.h>
#define AGENTOS_TEST_HOST 1
#define AGENTOS_LOG_RING_TEST 1
#include "../../services/serial-mux/serial_pd.c"
#include "contracts/serial_status_frame.h"
#include "contracts/serial_output_frame.h"

static uint32_t regs[1024];
static uint8_t page[2][SERIAL_TRANSFER_PAGE];
static sel4_msg_t req, rep;
static const sel4_badge_t owner = SERIAL_TRANSFER_BADGE(0);

// Exercise all eight STATUS slots with nonzero counters and poisoned
// buffers. A closed slot can retain the old owner's badge in memory.
static void check_status_matrix(void)
{
    serial_pd_test_init();
    for (unsigned slot = 0; slot < SERIAL_MAX_CLIENTS; ++slot) {
        clients[slot].owner = SERIAL_TRANSFER_BADGE(slot);
        clients[slot].rx_count = UINT32_MAX - slot;
        clients[slot].tx_count = UINT32_C(0x81234567) + slot;
        clients[slot].err_flags = SERIAL_ERR_TX_STALLED;
        for (unsigned open = 0; open < 2; ++open) {
            clients[slot].open = open;
            for (unsigned caller = 0; caller < SERIAL_MAX_CLIENTS; ++caller) {
                sel4_badge_t badge = SERIAL_TRANSFER_BADGE(caller);
                uint64_t mr[8], want[8] = {SEL4_ERR_BAD_ARG, 4, SERIAL_ERR_BAD_SLOT};
                if (open && caller == slot) {
                    want[0] = SEL4_ERR_OK;
                    want[1] = 20;
                    want[2] = (UINT64_C(115200) << 32) | SERIAL_OK;
                    want[3] = ((UINT64_C(0x81234567) + slot) << 32) | (UINT32_MAX - slot);
                    want[4] = SERIAL_ERR_TX_STALLED;
                }
                sel4_msg_t status;
                memset(&status, 0xa5, sizeof(status));
                memset(mr, 0xff, sizeof(mr));
                status.opcode = serial_status(badge, slot, &status);
                assert(serial_encode_reply(&status, mr) == want[0]);
                assert(!memcmp(mr, want, sizeof(mr)));
            }
        }
    }
    serial_pd_test_init();
    puts("PASS: PL011 STATUS full replies for all 128 owner, slot and open-state combinations");
}

static void check_reply_encoding(void)
{
    sel4_msg_t reply = {0};
    uint64_t mr[8];
    for (unsigned len = 0; len <= sizeof(reply.data) + 2; ++len) {
        reply.length = len == sizeof(reply.data) + 2 ? UINT32_MAX : len;
        bool valid = len == 0 || len == 4 || len == 8 || len == 20;
        for (unsigned seed = 0; seed < 256; ++seed) {
            reply.opcode = seed ? SEL4_ERR_BAD_ARG : SEL4_ERR_OK;
            for (unsigned i = 0; i < sizeof(reply.data); ++i)
                reply.data[i] = (uint8_t)(seed + 29 * i);
            for (unsigned i = 0; i < 8; ++i) mr[i] = UINT64_MAX;
            uint32_t label = serial_encode_reply(&reply, mr);
            assert(label == (valid ? reply.opcode : SEL4_ERR_INTERNAL));
            assert(mr[0] == label && mr[1] == (valid ? len : 0));
            for (unsigned i = 0; i < sizeof(reply.data); ++i) {
                uint8_t actual = (uint8_t)(mr[2 + i / 8] >> (8 * (i % 8)));
                assert(actual == (valid && i < len ? reply.data[i] : 0));
            }
        }
    }
    puts("PASS: PL011 reply encoding preserves declared bytes and clears every unused byte");
}

static void check_output_frames(void)
{
    const uint64_t frames[][8] = {
        {SEL4_ERR_OK, 8, SERIAL_OK | (UINT64_C(7) << 32)},
        {SEL4_ERR_BUSY, 8, SERIAL_ERR_UNAVAILABLE | (UINT64_C(2) << 32)},
        {SEL4_ERR_BAD_ARG, 4, SERIAL_ERR_BAD_SLOT},
    };
    for (unsigned k = 0; k < sizeof(frames) / sizeof(frames[0]); ++k) {
        uint64_t mr[8];
        memcpy(mr, frames[k], sizeof(mr));
        const uint64_t label = mr[0];
        assert(serial_output_frame_valid(label, 8, 0, 0, mr));
        for (unsigned bit = 0; bit < 64; ++bit) {
            uint64_t mask = UINT64_C(1) << bit;
            assert(!serial_output_frame_valid(label ^ mask, 8, 0, 0, mr));
            assert(!serial_output_frame_valid(label, 8 ^ mask, 0, 0, mr));
            assert(!serial_output_frame_valid(label, 8, mask, 0, mr));
            assert(!serial_output_frame_valid(label, 8, 0, mask, mr));
            for (unsigned word = 0; word < 8; ++word) {
                mr[word] ^= mask;
                /* The caller checks the slot or byte count separately. */
                bool value = word == 2 && bit >= 32 && label != SEL4_ERR_BAD_ARG;
                assert(serial_output_frame_valid(label, 8, 0, 0, mr) == value);
                mr[word] ^= mask;
            }
        }
        mr[0] |= UINT64_C(1) << 32;
        assert(!serial_output_frame_valid(mr[0], 8, 0, 0, mr));
    }
    puts("PASS: PL011 collector receipt metadata, status and zero padding");
}

/* Flip every bit in both response shapes. Only success payload fields
 * may vary freely. Wrong values within them are the caller's concern. */
static void check_status_frames(void)
{
    /* Overwrite every bit of stale request and reply storage. */
    for (unsigned bit = 0; bit <= 32; ++bit) {
        uint32_t slot = bit == 32 ? UINT32_MAX : UINT32_C(1) << bit;
        uint64_t request[8];
        for (unsigned i = 0; i < 8; ++i) request[i] = UINT64_MAX;
        serial_status_request(MSG_SERIAL_STATUS, slot, request);
        assert(request[0] == MSG_SERIAL_STATUS && request[1] == 4);
        assert(request[2] == slot);
        for (unsigned i = 3; i < 8; ++i) assert(request[i] == 0);
    }
    uint64_t rejected[8] = { SEL4_ERR_BAD_ARG };
    assert(serial_status_rejected(SEL4_ERR_BAD_ARG, 8, 0, 0, rejected));
    for (unsigned bit = 0; bit < 64; ++bit) {
        uint64_t mask = UINT64_C(1) << bit;
        assert(!serial_status_rejected(SEL4_ERR_BAD_ARG ^ mask, 8, 0, 0, rejected));
        assert(!serial_status_rejected(SEL4_ERR_BAD_ARG, 8 ^ mask, 0, 0, rejected));
        assert(!serial_status_rejected(SEL4_ERR_BAD_ARG, 8, mask, 0, rejected));
        assert(!serial_status_rejected(SEL4_ERR_BAD_ARG, 8, 0, mask, rejected));
        for (unsigned i = 0; i < 8; ++i) {
            rejected[i] ^= mask;
            assert(!serial_status_rejected(SEL4_ERR_BAD_ARG, 8, 0, 0, rejected));
            rejected[i] ^= mask;
        }
    }
    for (unsigned denied = 0; denied < 2; denied++) {
        uint64_t label = denied ? SEL4_ERR_BAD_ARG : SEL4_ERR_OK;
        uint64_t mr[8] = { label, denied ? 4 : sizeof(struct serial_reply_status),
            denied ? SERIAL_ERR_BAD_SLOT : SERIAL_OK };
        assert(serial_status_frame_valid(label, 8, 0, 0, mr));
        for (unsigned bit = 0; bit < 64; bit++) {
            uint64_t mask = UINT64_C(1) << bit;
            assert(!serial_status_frame_valid(label ^ mask, 8, 0, 0, mr));
            assert(!serial_status_frame_valid(label, 8 ^ mask, 0, 0, mr));
            assert(!serial_status_frame_valid(label, 8, mask, 0, mr));
            assert(!serial_status_frame_valid(label, 8, 0, mask, mr));
            for (unsigned i = 0; i < 8; i++) {
                mr[i] ^= mask;
                bool data = !denied && ((i == 2 && bit >= 32) ||
                                        i == 3 || (i == 4 && bit < 32));
                assert(serial_status_frame_valid(label, 8, 0, 0, mr) == data);
                mr[i] ^= mask;
            }
        }
        mr[0] |= UINT64_C(1) << 32;
        assert(!serial_status_frame_valid(mr[0], 8, 0, 0, mr));
    }
    uint64_t idle[8] = { SEL4_ERR_OK, sizeof(struct serial_reply_status),
        (UINT64_C(115200) << 32) | SERIAL_OK };
    assert(serial_status_idle_slot(idle));
    for (unsigned i = 2; i <= 4; ++i) {
        for (unsigned bit = 0; bit < 64; ++bit) {
            idle[i] ^= UINT64_C(1) << bit;
            assert(!serial_status_idle_slot(idle));
            idle[i] ^= UINT64_C(1) << bit;
        }
    }
    puts("PASS: PL011 status receipt header and payload mutations");
}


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
    test_policy.clients = 3;
    uint32_t index;
    assert(!transfer_index(SERIAL_TRANSFER_BADGE(63), &index));
    test_policy.clients |= UINT64_C(1) << 63;
    assert(transfer_index(SERIAL_TRANSFER_BADGE(63), &index) && index == 64);
    test_policy.clients = 3;
    hw_ready = true;
    regs[UART_FR/4] = UART_FR_RXFE;
    const uint64_t first = SERIAL_TRANSFER_BADGE(0), next = SERIAL_TRANSFER_BADGE(1);
    test_policy.receive = 3;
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

static void check_operation_grants(void)
{
    static uint8_t pages[3][SERIAL_TRANSFER_PAGE];
    const sel4_badge_t reader = SERIAL_TRANSFER_BADGE(0);
    const sel4_badge_t writer = SERIAL_TRANSFER_BADGE(1);
    serial_pd_test_init();
    test_policy.clients = 3;
    test_policy.receive = 1;
    serial_shmem_vaddr = (uintptr_t)pages;
    uart_mmio_vaddr = (uintptr_t)regs;
    regs[UART_FR/4] = UART_FR_RXFE;
    hw_ready = true;
    req = (sel4_msg_t){.opcode = MSG_SERIAL_OPEN, .length = 4};
    assert(serial_pd_dispatch_one(reader, &req, &rep) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 0);
    assert(serial_pd_dispatch_one(writer, &req, &rep) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 1);
    deliver_rx('Y', SERIAL_ERR_PARITY);
    assert(clients[0].rx_count == 1 && clients[0].err_flags == SERIAL_ERR_PARITY);
    assert(!clients[1].rx_count && !clients[1].err_flags);
    assert(clients[1].rx.head == clients[1].rx.tail);
    req.opcode = MSG_SERIAL_READ;
    req.length = 8;
    data_wr32(req.data, 4, 1u);
    assert(serial_pd_dispatch_one(reader, &req, &rep) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 1);
    assert(pages[1][0] == 'Y');
    data_wr32(req.data, 0, 1u);
    pages[2][SERIAL_SHMEM_SLOT_OFFSET(1)] = '!';
    assert(serial_pd_dispatch_one(writer, &req, &rep) == SEL4_ERR_FORBIDDEN);
    assert(rep.length == 4 && data_rd32(rep.data, 0) == SERIAL_ERR_DENIED);
    assert(pages[2][SERIAL_SHMEM_SLOT_OFFSET(1)] == '!');
    data_wr32(req.data, 0, 0);
    req.opcode = MSG_SERIAL_CONFIGURE;
    req.length = 12;
    data_wr32(req.data, 4, 9600u);
    uint32_t prior = regs[UART_IBRD/4];
    assert(serial_pd_dispatch_one(reader, &req, &rep) == SEL4_ERR_FORBIDDEN);
    assert(rep.length == 4 && data_rd32(rep.data, 0) == SERIAL_ERR_DENIED);
    assert(regs[UART_IBRD/4] == prior && line_baud == 115200u);
    req.opcode = MSG_SERIAL_CLOSE;
    req.length = 4;
    assert(serial_pd_dispatch_one(reader, &req, &rep) == SEL4_ERR_OK);
    req.opcode = MSG_SERIAL_OPEN;
    assert(serial_pd_dispatch_one(writer, &req, &rep) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 0);
    deliver_rx('Z', SERIAL_ERR_OVERRUN);
    assert(!clients[0].receive && !clients[0].configure);
    assert(!clients[0].rx_count && !clients[0].err_flags);
    puts("PASS: PL011 input and baud authority, RX counters, errors and reuse");
}

static void check_bounded_rx(void)
{
    serial_pd_test_init();
    test_policy.clients = test_policy.receive = 3;
    uart_mmio_vaddr = (uintptr_t)regs;
    serial_shmem_vaddr = (uintptr_t)page;
    hw_ready = true;
    req = (sel4_msg_t){0};
    assert(dispatch(MSG_SERIAL_OPEN, 4, 0) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 0);
    regs[UART_FR/4] = 0; /* RX never empty */
    regs[UART_DR/4] = 'x';
    poll_hw_rx();
    assert(clients[0].rx_count == 64);
    regs[UART_DR/4] = 'y';
    assert(dispatch(MSG_SERIAL_READ, 8, 128) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 128);
    for (unsigned i = 0; i < 128; ++i) assert(page[1][i] == (i < 64 ? 'x' : 'y'));
    regs[UART_FR/4] = UART_FR_RXFE;
    for (unsigned i = 0; i < SERIAL_RX_CAPACITY; ++i) deliver_rx((uint8_t)i, 0);
    assert(clients[0].err_flags == 0);
    assert(serial_pd_dispatch_one(SERIAL_TRANSFER_BADGE(1),
        &(sel4_msg_t){.opcode = MSG_SERIAL_OPEN, .length = 4}, &rep) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 1);
    deliver_rx('z', SERIAL_ERR_FRAMING);
    assert(clients[1].err_flags == SERIAL_ERR_FRAMING && clients[1].rx_count == 1);
    assert(dispatch(MSG_SERIAL_STATUS, 4, 0) == SEL4_ERR_OK);
    assert(data_rd32(rep.data, 8) == 128 + SERIAL_RX_CAPACITY + 1);
    assert(data_rd32(rep.data, 16) == (SERIAL_ERR_RX_DROPPED | SERIAL_ERR_FRAMING));
    assert(dispatch(MSG_SERIAL_READ, 8, UINT32_MAX) == SEL4_ERR_OK);
    receipt(SERIAL_OK, SERIAL_RX_CAPACITY);
    for (unsigned i = 0; i < SERIAL_RX_CAPACITY; ++i) assert(page[1][i] == (uint8_t)i);
    assert(dispatch(MSG_SERIAL_CLOSE, 4, 0) == SEL4_ERR_OK);
    assert(dispatch(MSG_SERIAL_OPEN, 4, 0) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 0);
    assert(!clients[0].rx_count && !clients[0].err_flags);
    puts("PASS: bounded RX poll, per-slot overflow, retained prefix and reset");
}

static void expect_open(sel4_badge_t badge, uint32_t port, uint32_t code, uint32_t slot)
{
    sel4_msg_t open = {.opcode = MSG_SERIAL_OPEN, .length = sizeof(struct serial_req_open)};
    data_wr32(open.data, 0, port);
    memset(&rep, 0xa5, sizeof(rep));
    uint32_t result = serial_pd_dispatch_one(badge, &open, &rep);
    assert(result == (code == SERIAL_OK ? SEL4_ERR_OK : SEL4_ERR_NO_MEM));
    receipt(code, slot);
    for (unsigned i = 8; i < sizeof(rep.data); ++i) assert(rep.data[i] == 0);
}

/* A former owner must get the same reply for a closed slot, a slot
 * reassigned to another badge and a slot outside the table. */
static void check_slot_denials(sel4_badge_t former, uint32_t slot)
{
    static const sel4_msg_t requests[] = {
        {.opcode = MSG_SERIAL_STATUS, .length = sizeof(struct serial_req_status)},
        {.opcode = MSG_SERIAL_READ, .length = sizeof(struct serial_req_read)},
        {.opcode = MSG_SERIAL_WRITE, .length = sizeof(struct serial_req_write)},
        {.opcode = MSG_SERIAL_CONFIGURE, .length = sizeof(struct serial_req_configure)},
        {.opcode = MSG_SERIAL_CLOSE, .length = sizeof(struct serial_req_close)},
    };
    serial_client_t before[SERIAL_MAX_CLIENTS];
    memcpy(before, clients, sizeof(before));
    for (unsigned i = 0; i < sizeof(requests)/sizeof(requests[0]); ++i) {
        sel4_msg_t op = requests[i];
        uint32_t prior_dr = regs[UART_DR/4];
        data_wr32(op.data, 0, slot);
        data_wr32(op.data, 4, op.opcode == MSG_SERIAL_CONFIGURE ? 9600u : 1u);
        memset(&rep, 0xa5, sizeof(rep));
        assert(serial_pd_dispatch_one(former, &op, &rep) == SEL4_ERR_BAD_ARG);
        assert(rep.opcode == SEL4_ERR_BAD_ARG && rep.length == 4);
        assert(data_rd32(rep.data, 0) == SERIAL_ERR_BAD_SLOT);
        for (unsigned j = 4; j < sizeof(rep.data); ++j) assert(rep.data[j] == 0);
        assert(memcmp(before, clients, sizeof(before)) == 0);
        assert(regs[UART_DR/4] == prior_dr);
    }
}

/* Close with a pending receive queue, then assign the same slot to
 * another badge. A third reader must keep its own queued stream. */
static void check_unread_handoff(void)
{
    static uint8_t pages[4][SERIAL_TRANSFER_PAGE];
    const sel4_badge_t former = SERIAL_TRANSFER_BADGE(0);
    const sel4_badge_t peer = SERIAL_TRANSFER_BADGE(1);
    const sel4_badge_t next = SERIAL_TRANSFER_BADGE(2);
    serial_pd_test_init();
    test_policy.clients = test_policy.receive = 7;
    serial_shmem_vaddr = (uintptr_t)pages;
    uart_mmio_vaddr = (uintptr_t)regs;
    regs[UART_FR/4] = UART_FR_RXFE;
    hw_ready = true;
    for (unsigned n = 1; n <= SERIAL_RX_CAPACITY + 1; ++n) {
        expect_open(former, 0, SERIAL_OK, 0);
        if (n == 1) expect_open(peer, 0, SERIAL_OK, 1);
        for (unsigned i = 0; i < n; ++i)
            deliver_rx((uint8_t)(n + i), SERIAL_ERR_PARITY);
        sel4_msg_t close = {.opcode = MSG_SERIAL_CLOSE, .length = 4};
        assert(serial_pd_dispatch_one(former, &close, &rep) == SEL4_ERR_OK);
        expect_open(next, 0, SERIAL_OK, 0);
        check_slot_denials(former, 0);
        sel4_msg_t status = {.opcode = MSG_SERIAL_STATUS, .length = 4};
        assert(serial_pd_dispatch_one(next, &status, &rep) == SEL4_ERR_OK);
        assert(rep.length == 20 && !data_rd32(rep.data, 8) &&
               !data_rd32(rep.data, 12) && !data_rd32(rep.data, 16));
        sel4_msg_t read_req = {.opcode = MSG_SERIAL_READ, .length = 8};
        data_wr32(read_req.data, 4, UINT32_MAX);
        memset(pages[3], 0xa5, sizeof(pages[3]));
        assert(serial_pd_dispatch_one(next, &read_req, &rep) == SEL4_ERR_OK);
        if (data_rd32(rep.data, 4))
            fprintf(stderr, "reassigned slot returned %u bytes after close with %u pending\n",
                    data_rd32(rep.data, 4), n);
        receipt(SERIAL_OK, 0);
        for (unsigned i = 0; i < sizeof(pages[3]); ++i) assert(pages[3][i] == 0xa5);
        data_wr32(read_req.data, 0, 1);
        assert(serial_pd_dispatch_one(peer, &read_req, &rep) == SEL4_ERR_OK);
        unsigned retained = n > SERIAL_RX_CAPACITY ? SERIAL_RX_CAPACITY : n;
        receipt(SERIAL_OK, retained);
        for (unsigned i = 0; i < retained; ++i)
            assert(pages[2][SERIAL_SHMEM_SLOT_OFFSET(1) + i] == (uint8_t)(n + i));
        assert(serial_pd_dispatch_one(next, &close, &rep) == SEL4_ERR_OK);
    }
    puts("PASS: unread PL011 handoff through overflow with a live peer");
}

/* Long-lived clients can cross both 32-bit counters without reopening.
 * Seed just before rollover, then advance counters through real dispatch. */
static void check_status_rollover(void)
{
    serial_pd_test_init();
    test_policy.clients = test_policy.receive = 3;
    uart_mmio_vaddr = (uintptr_t)regs;
    serial_shmem_vaddr = (uintptr_t)page;
    regs[UART_FR/4] = UART_FR_RXFE | (1u << 7);
    hw_ready = true;
    req = (sel4_msg_t){0};
    expect_open(owner, 0, SERIAL_OK, 0);
    clients[0].rx_count = UINT32_MAX;
    clients[0].tx_count = UINT32_MAX - 1u;
    deliver_rx('a', SERIAL_ERR_FRAMING);
    page[1][0] = 'X';
    page[1][1] = 'Y';
    assert(dispatch(MSG_SERIAL_WRITE, 8, 1) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 1);
    for (unsigned i = 0; i < 2; ++i) {
        memset(&rep, 0xa5, sizeof(rep));
        assert(dispatch(MSG_SERIAL_STATUS, 4, UINT32_MAX) == SEL4_ERR_OK);
        assert(rep.length == sizeof(struct serial_reply_status));
        assert(data_rd32(rep.data, 0) == SERIAL_OK && data_rd32(rep.data, 4) == 115200);
        assert(data_rd32(rep.data, 8) == i);
        assert(data_rd32(rep.data, 12) == (i ? 1u : UINT32_MAX));
        assert(data_rd32(rep.data, 16) == SERIAL_ERR_FRAMING);
        for (unsigned j = rep.length; j < sizeof(rep.data); ++j) assert(!rep.data[j]);
        check_slot_denials(SERIAL_TRANSFER_BADGE(1), 0);
        if (!i) {
            deliver_rx('b', 0);
            assert(dispatch(MSG_SERIAL_WRITE, 8, 2) == SEL4_ERR_OK);
            receipt(SERIAL_OK, 2);
        }
    }
    assert(dispatch(MSG_SERIAL_READ, 8, 2) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 2);
    assert(page[1][0] == 'a' && page[1][1] == 'b');
    puts("PASS: PL011 status across RX/TX rollover, sticky errors, queued data and denial");
}

// Exercise the actual STATUS/WRITE helpers without the host dispatcher's
// blanket clear. Stale service bytes must never survive wire encoding.
static void check_reused_reply(void)
{
    serial_pd_test_init();
    test_policy.clients = 1;
    uart_mmio_vaddr = (uintptr_t)regs;
    serial_shmem_vaddr = (uintptr_t)page;
    hw_ready = true;
    expect_open(owner, 0, SERIAL_OK, 0);
    for (unsigned seed = 0; seed <= UINT8_MAX; ++seed) {
        for (unsigned path = 0; path < 5; ++path) {
            uint64_t mr[8], want[8] = {0};
            memset(mr, 0xff, sizeof(mr));
            memset(&rep, seed, sizeof(rep));
            rep.length = 0;
            clients[0].rx_count = 0xabcdef01;
            clients[0].tx_count = 0x76543210;
            clients[0].err_flags = SERIAL_ERR_TX_STALLED;
            regs[UART_FR/4] = UART_FR_RXFE | (path == 2 ? UART_FR_TXFF : 0);
            sel4_badge_t caller = path >= 3 ? SERIAL_TRANSFER_BADGE(1) : owner;
            if (path == 0 || path == 3)
                rep.opcode = serial_status(caller, 0, &rep);
            else
                rep.opcode = serial_write(caller, UINT64_C(1) << 32, &rep);
            if (path >= 3) {
                want[0] = SEL4_ERR_BAD_ARG;
                want[1] = 4;
                want[2] = SERIAL_ERR_BAD_SLOT;
            } else if (!path) {
                want[0] = SEL4_ERR_OK;
                want[1] = 20;
                want[2] = (UINT64_C(115200) << 32) | SERIAL_OK;
                want[3] = UINT64_C(0x76543210abcdef01);
                want[4] = SERIAL_ERR_TX_STALLED;
            } else {
                want[0] = path == 1 ? SEL4_ERR_OK : SEL4_ERR_BUSY;
                want[1] = 8;
                want[2] = path == 1 ? (UINT64_C(1) << 32) | SERIAL_OK : SERIAL_ERR_UNAVAILABLE;
            }
            assert(serial_encode_reply(&rep, mr) == want[0]);
            assert(!memcmp(mr, want, sizeof(mr)));
            assert(clients[0].tx_count == 0x76543210u + (path == 1));
        }
    }
    puts("PASS: PL011 reused STATUS and WRITE replies across 1280 poisoned frames");
}
static void check_tx_lengths(void)
{
    serial_pd_test_init();
    test_policy.clients = 1;
    uart_mmio_vaddr = (uintptr_t)regs;
    serial_shmem_vaddr = (uintptr_t)page;
    hw_ready = true;
    req = (sel4_msg_t){0};
    expect_open(owner, 0, SERIAL_OK, 0);
    for (unsigned i = 0; i < SERIAL_MAX_WRITE_BYTES; ++i)
        page[1][i] = (uint8_t)(i ^ 0xa5u);
    uint32_t total = 0;
    for (uint32_t i = 0; i <= SERIAL_MAX_WRITE_BYTES + 2; ++i) {
        uint32_t requested = i == SERIAL_MAX_WRITE_BYTES + 2 ? UINT32_MAX : i;
        uint32_t accepted = requested > SERIAL_MAX_WRITE_BYTES ? SERIAL_MAX_WRITE_BYTES : requested;
        regs[UART_FR/4] = UART_FR_RXFE | (1u << 7); /* TXFE */
        regs[UART_DR/4] = 0xdead;
        assert(dispatch(MSG_SERIAL_WRITE, 8, requested) == SEL4_ERR_OK);
        receipt(SERIAL_OK, accepted);
        total += accepted;
        uint32_t last = accepted ? page[1][accepted-1] : 0xdead;
        assert(regs[UART_DR/4] == last);
        /* An empty FIFO observation from the prior RPC cannot grant space. */
        regs[UART_FR/4] = UART_FR_RXFE | UART_FR_TXFF;
        assert(dispatch(MSG_SERIAL_WRITE, 8, 1) == SEL4_ERR_BUSY);
        receipt(SERIAL_ERR_UNAVAILABLE, 0);
        assert(regs[UART_DR/4] == last);
        assert(dispatch(MSG_SERIAL_STATUS, 4, 0) == SEL4_ERR_OK);
        assert(data_rd32(rep.data, 12) == total);
        assert(data_rd32(rep.data, 16) == SERIAL_ERR_TX_STALLED);
    }
    test_policy.collector_badge = owner;
    regs[UART_FR/4] = UART_FR_RXFE | (1u << 7);
    assert(dispatch(MSG_SERIAL_WRITE, 8, UINT32_MAX) == SEL4_ERR_OK);
    receipt(SERIAL_OK, SERIAL_COLLECTOR_WRITE_BYTES);
    test_policy.collector_badge = SERIAL_TRANSFER_BADGE(1);
    assert(dispatch(MSG_SERIAL_WRITE, 8, UINT32_MAX) == SEL4_ERR_OK);
    receipt(SERIAL_OK, SERIAL_MAX_WRITE_BYTES);
    puts("PASS: PL011 payload bounds and full FIFO after every accepted length");
}

static void check_reservations(void)
{
    const sel4_badge_t log = SERIAL_TRANSFER_BADGE(63);
    const sel4_badge_t peer = SERIAL_TRANSFER_BADGE(5);
    for (unsigned position = 0; position < 3; ++position) {
        serial_pd_test_init();
        test_policy.clients = UINT64_MAX;
        test_policy.collector_badge = log;
        for (unsigned i = 0; i < 5; ++i)
            expect_open(SERIAL_TRANSFER_BADGE(i), 0, SERIAL_OK, i);
        for (unsigned i = 0; i < 3; ++i) {
            expect_open(peer, i, SERIAL_ERR_NO_SLOTS, 0);
            expect_open(i == position ? log : 0, 0, SERIAL_OK, 5+i);
            assert(!clients[5+i].receive && !clients[5+i].configure);
        }
        expect_open(0, 1, SERIAL_ERR_QUOTA, 0);
        expect_open(log, 1, SERIAL_ERR_NO_SLOTS, 0);
        sel4_msg_t close = {.opcode = MSG_SERIAL_CLOSE, .length = sizeof(struct serial_req_close)};
        assert(serial_pd_dispatch_one(owner, &close, &rep) == SEL4_ERR_OK);
        check_slot_denials(owner, 0);
        expect_open(peer, 0, SERIAL_OK, 0);
        check_slot_denials(owner, 0);
        check_slot_denials(owner, SERIAL_MAX_CLIENTS);
        check_slot_denials(owner, UINT32_MAX);
        assert(clients[0].open && clients[0].owner == peer);
        data_wr32(close.data, 0, 5+position);
        assert(serial_pd_dispatch_one(log, &close, &rep) == SEL4_ERR_OK);
        expect_open(peer, 1, SERIAL_ERR_NO_SLOTS, 0);
        expect_open(log, 0, SERIAL_OK, 5+position);
        /* Same low word, all high bits set. A different owner cannot
         * transmit even when the requested length would be clamped. */
        uint32_t slot = 5 + position;
        uint64_t payload = ((uint64_t)UINT32_MAX << 32) | slot;
        regs[UART_DR/4] = 0xdead;
        rep = (sel4_msg_t){0};
        assert(serial_write(peer, payload, &rep) == SEL4_ERR_BAD_ARG);
        assert(rep.length == 4 && data_rd32(rep.data, 0) == SERIAL_ERR_BAD_SLOT);
        assert(regs[UART_DR/4] == 0xdead && clients[slot].tx_count == 0);
    }
    puts("PASS: PL011 aggregate quota, root and collector reservations, reuse and denial tails");
}

static int line_request(sel4_badge_t owner, uint32_t op, uint32_t slot, uint32_t baud)
{
    req = (sel4_msg_t){.opcode = op, .length = op == MSG_SERIAL_CONFIGURE ? 12 : 4};
    data_wr32(req.data, 0, slot);
    data_wr32(req.data, 4, baud);
    data_wr32(req.data, 8, 7);
    return serial_pd_dispatch_one(owner, &req, &rep);
}

static void check_shared_rate(void)
{
    const sel4_badge_t master = SERIAL_TRANSFER_BADGE(0);
    const sel4_badge_t peer = SERIAL_TRANSFER_BADGE(1);
    serial_pd_test_init();
    test_policy.clients = 3;
    test_policy.configure = 1;
    uart_mmio_vaddr = (uintptr_t)regs;
    regs[UART_FR/4] = UART_FR_RXFE;
    hw_ready = pl011_init();
    assert(line_request(master, MSG_SERIAL_OPEN, 0, 0) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 0);
    assert(line_request(peer, MSG_SERIAL_OPEN, 0, 0) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 1);
    clients[1].tx_count = 83;
    assert(line_request(master, MSG_SERIAL_CONFIGURE, 0, 38400) == SEL4_ERR_OK);
    assert(line_request(peer, MSG_SERIAL_STATUS, 1, 0) == SEL4_ERR_OK);
    assert(data_rd32(rep.data, 4) == 38400 && data_rd32(rep.data, 12) == 83);
    assert(!clients[1].flags && clients[0].flags == 7);
    assert(line_request(peer, MSG_SERIAL_CONFIGURE, 1, 9600) == SEL4_ERR_FORBIDDEN);
    assert(line_request(master, MSG_SERIAL_CONFIGURE, 0, 123) == SEL4_ERR_BAD_ARG);
    regs[UART_FR/4] |= UART_FR_BUSY;
    assert(line_request(master, MSG_SERIAL_CONFIGURE, 0, 9600) == SEL4_ERR_BUSY);
    regs[UART_FR/4] = UART_FR_RXFE;
    assert(line_request(master, MSG_SERIAL_CLOSE, 0, 0) == SEL4_ERR_OK);
    assert(line_request(master, MSG_SERIAL_OPEN, 1, 0) == SEL4_ERR_OK);
    receipt(SERIAL_OK, 0);
    assert(line_request(master, MSG_SERIAL_STATUS, 0, 0) == SEL4_ERR_OK);
    assert(data_rd32(rep.data, 4) == 38400 && !data_rd32(rep.data, 12));
    assert(line_request(master, MSG_SERIAL_CONFIGURE, 0, 9600) == SEL4_ERR_BAD_ARG);
    assert(data_rd32(rep.data, 0) == SERIAL_ERR_BAD_BAUD && !clients[0].flags);
    assert(line_request(master, MSG_SERIAL_CONFIGURE, 0, 38400) == SEL4_ERR_OK);
    assert(clients[0].flags == 7 && regs[UART_IBRD/4] == 39);
    assert(line_request(peer, MSG_SERIAL_STATUS, 1, 0) == SEL4_ERR_OK);
    assert(data_rd32(rep.data, 4) == 38400 && data_rd32(rep.data, 12) == 83);
}

int main(void)
{
    check_reply_encoding();
    check_status_frames();
    check_output_frames();
    const uint64_t ops[] = {MSG_SERIAL_OPEN, MSG_SERIAL_CLOSE, MSG_SERIAL_STATUS,
                            MSG_SERIAL_READ, MSG_SERIAL_WRITE, MSG_SERIAL_CONFIGURE};
    const uint64_t sizes[] = {sizeof(struct serial_req_open), sizeof(struct serial_req_close),
                              sizeof(struct serial_req_status), sizeof(struct serial_req_read),
                              sizeof(struct serial_req_write), sizeof(struct serial_req_configure)};
    for (unsigned i = 0; i < sizeof(ops)/sizeof(*ops); ++i) {
        uint64_t op = ops[i], n = sizes[i];
        assert(serial_header(op, op, n) == SEL4_ERR_OK);
        assert(serial_header(op ^ 1u, op, n) == SEL4_ERR_BAD_ARG);
        assert(serial_header(op, op, n + 1) == SEL4_ERR_BAD_ARG);
        assert(serial_header(op, op, n - 1) == SEL4_ERR_BAD_ARG);
        for (unsigned bit = 32; bit < 64; ++bit) {
            uint64_t high = UINT64_C(1) << bit;
            assert(serial_header(op, op | high, n) == SEL4_ERR_BAD_ARG);
            assert(serial_header(op | high, op | high, n) == SEL4_ERR_BAD_ARG);
            assert(serial_header(op, op, n | high) == SEL4_ERR_BAD_ARG);
        }
    }
    assert(serial_header(UINT32_MAX, UINT32_MAX, 4) == SEL4_ERR_INVALID_OP);
    serial_pd_test_init();
    test_policy.clients = 1;
    test_policy.configure = 1;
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
    memcpy(page[1], "TX!", 3);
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
    assert(line_baud == 115200 && !clients[0].flags);
    regs[UART_FR/4] = UART_FR_RXFE;
    assert(dispatch(MSG_SERIAL_CONFIGURE, 12, 9600) == SEL4_ERR_OK);
    assert(regs[UART_IBRD/4] == 156 && line_baud == 9600 && clients[0].flags == 7);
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
    check_unread_handoff();
    check_operation_grants();
    check_bounded_rx();
    check_reservations();
    check_status_rollover();
    check_tx_lengths();
    check_shared_rate();
    check_reused_reply();
    check_status_matrix();
    puts("PASS: PL011 busy rollback, owner denial, prefix accounting, stall and reuse");
}
