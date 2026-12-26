// SPDX-License-Identifier: BSD-2-Clause
// QEMU virt second UART. All three polling PDs have bounded MCS budgets.
#include <microkit.h>
#include <platform/arm_port.h>
#include <arm_port.h>

#define BACK ((arm_port_t *)0x5001000)
#define FRONT ((arm_port_t *)0x5002000)
void notified(microkit_channel ch) { (void)ch; }

#if defined(role_serial_pd)
#define REG(offset) (*(volatile uint32_t *)(0x5000000u + (offset)))
void init(void)
{
    serial_queue_handle_t rx = arm_fifo(&BACK->rx), tx = arm_fifo(&BACK->tx);
    REG(0x30) = 0;
    REG(0x38) = 0;
    REG(0x44) = 0x7ff;
    REG(0x24) = 13;
    REG(0x28) = 1;
    REG(0x2c) = 0x70;
    REG(0x30) = 0x301;
    microkit_dbg_puts("AOS node management UART ready\n");
    for (;;) {
        uint32_t flags = REG(0x18);
        if (!(flags & 16) && !serial_queue_full(&rx, rx.queue->tail)) {
            uint32_t data = REG(0);
            if (data & 0xf00) {
                microkit_dbg_puts("AOS node UART error FAILED\n");
                return;
            }
            serial_enqueue(&rx, (char)data);
        }
        char c;
        if (!(flags & 32) && !serial_dequeue(&tx, &c)) REG(0) = (uint8_t)c;
    }
}
#elif defined(role_serial_virt)
static void forward(serial_queue_handle_t *src, serial_queue_handle_t *dst)
{
    char c;
    if (!serial_queue_full(dst, dst->queue->tail) && !serial_dequeue(src, &c))
        serial_enqueue(dst, c);
}

void init(void)
{
    serial_queue_handle_t in = arm_fifo(&BACK->rx), out = arm_fifo(&BACK->tx);
    serial_queue_handle_t rx = arm_fifo(&FRONT->rx), tx = arm_fifo(&FRONT->tx);
    for (;;) {
        forward(&in, &rx);
        forward(&tx, &out);
    }
}
#else
static uint8_t checksum(const void *frame, unsigned len)
{
    uint8_t result = 0;
    for (unsigned i = 0; i < len; i++) result ^= ((const uint8_t *)frame)[i];
    return result;
}

static int dispatch(const arm_request_t *req, arm_reply_t *reply)
{
    static unsigned next = 1;
    reply->version = PORT_VERSION;
    reply->seq = req->seq;
    reply->result = INVALID_FRAME;
    if (req->version != PORT_VERSION || req->reserved[0] || req->reserved[1] ||
        checksum(req, sizeof(*req))) return 1;
    if (req->seq != next) {
        reply->result = WRONG_SEQUENCE;
        return 1;
    }
    // Keep the final sequence available until the slot is idle.
    if (next != UINT8_MAX) next++;
    else if (req->op == START) {
        reply->result = REFUSED;
        return 1;
    }
    if (req->op == START || req->op == STOP) {
        microkit_mr_set(0, req->worker);
        microkit_mr_set(1, req->epoch);
        microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(req->op, 2));
        seL4_Word label = microkit_msginfo_get_label(m);
        if (microkit_msginfo_get_count(m) || (label != GRANTED && label != REFUSED)) return 0;
        reply->result = label;
    } else if (req->op == STATUS && !req->worker && !req->epoch) {
        reply->result = GRANTED;
    } else return 1;
    microkit_msginfo m = microkit_ppcall(0, microkit_msginfo_new(STATUS, 0));
    if (microkit_msginfo_get_label(m) != GRANTED ||
        microkit_msginfo_get_count(m) != STATUS_WORDS) return 0;
    reply->active = microkit_mr_get(0);
    if (req->seq == UINT8_MAX && !reply->active && reply->result == GRANTED) next++;
    reply->epoch = microkit_mr_get(1);
    reply->retired = microkit_mr_get(2);
    for (unsigned i = 0; i < 4; i++) {
        uint64_t val = microkit_mr_get(3+i);
        for (unsigned j = 0; j < 8; j++) reply->counters[i][j] = val >> (j*8);
    }
    return 1;
}

void init(void)
{
    serial_queue_handle_t rx = arm_fifo(&FRONT->rx), tx = arm_fifo(&FRONT->tx);
    for (;;) {
        arm_request_t req;
        for (unsigned i = 0; i < sizeof(req); i++)
            while (serial_dequeue(&rx, (char *)&req+i)) {}
        arm_reply_t reply = {0};
        if (!dispatch(&req, &reply)) {
            microkit_dbg_puts("AOS node invalid manager response FAILED\n");
            return;
        }
        reply.check = checksum(&reply, sizeof(reply)-1);
        for (unsigned i = 0; i < sizeof(reply); i++)
            while (serial_enqueue(&tx, ((char *)&reply)[i])) {}
    }
}
#endif
