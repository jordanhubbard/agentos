/* SPDX-License-Identifier: BSD-2-Clause */
#pragma once
#include "contracts/compute_link.h"

_Static_assert(sizeof(struct aos_link_request) <= SERIAL_RX_CAPACITY, "request too large");
_Static_assert(2 * AOS_LINK_WORDS + 60 <= SERIAL_MAX_WRITE_BYTES, "reply too large");
_Static_assert(AOS_LINK_POINTS <= (unsigned)AOS_TILE_POINTS, "tile range");
static uint32_t link_input[AOS_LINK_POINTS], link_output[AOS_LINK_POINTS];

#if !defined(AGENTOS_TILE_NET) || defined(CM5_AUTH)
static void link_serial_read(uint8_t *dst, unsigned length)
{
    sel4_msg_t req = {.opcode = MSG_SERIAL_READ, .length = 8}, rep;
    serial_log_wr32(req.data, 0, log_channel.slot);
    volatile const uint8_t *page = (volatile const void *)(AGENTOS_SERIAL_SHMEM_VA +
        SERIAL_SHMEM_SLOT_OFFSET(log_channel.slot));
    unsigned used = 0;
    uint64_t start = ticks();
    while (used < length) {
        if (ticks() - start >= 120ULL * AOS_CHILD_PEER_HZ)
            fail("[child-spawn-parent] FAIL idle link\n");
        serial_log_wr32(req.data, 4, length - used);
        sel4_call(log_channel.ep, &req, &rep);
        uint32_t n = serial_log_rd32(rep.data, 4);
        if (rep.opcode != SEL4_ERR_OK || rep.length != 8 ||
            serial_log_rd32(rep.data, 0) || n > length - used)
            fail("[child-spawn-parent] FAIL link read\n");
        for (unsigned i = 0; i < n; ++i) dst[used++] = page[i];
        if (!n) seL4_Yield();
    }
}
#endif
#ifdef AGENTOS_TILE_NET
#include "tile_net.h"
#else
#define link_attach() ((void)0)
#define link_reply(req, status) ((void)0)
static void read_request(struct aos_link_request *frame)
{
    link_serial_read((uint8_t *)frame, sizeof(*frame));
}
#endif

static void serve_tiles(void)
{
    static const char digits[] = "0123456789abcdef";
    if (!serial_log_open(&log_channel) || log_channel.slot >= SERIAL_MAX_CLIENTS)
        fail("[child-spawn-parent] FAIL link slot\n");
    uint64_t hz;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(hz));
    if (hz != AOS_CHILD_PEER_HZ)
        fail("[child-spawn-parent] FAIL link counter frequency\n");
    for (unsigned i = 1; i <= AOS_TILE_PROBES; ++i) run_generation(i);
    tile.input = link_input;
    tile.output = link_output;
    struct aos_link_history history = {0};
    unsigned sequence = 1, denied = 0;
    link_attach();
#ifdef CM5_AUTH
    history.map = keys.prior_maps;
#endif
    serial_log_puts(&log_channel, AOS_LINK_READY "\n");
    for (;;) {
        struct aos_link_request req;
        read_request(&req);
        if (req.magic != AOS_LINK_MAGIC || req.sequence != sequence)
            goto reject;
#ifdef CM5_AUTH
        if (keys.mode == AOS_LINK_PARKED) {
            if (!aos_link_retire_valid(keys.mode, &req)) goto reject;
            serial_log_puts(&log_channel, "CM5_PARK_RETIRED\n");
            link_reply(&req, AOS_LINK_RETIRED);
            return;
        }
#endif
        if (!req.map && !req.offset && !req.count && history.map == AOS_LINK_MAPS) {
            if (!aos_link_input_valid(&req)) goto reject;
            begin_numeric_row(AOS_LINK_DONE);
            decimal(sequence - 1);
            serial_log_putc(&log_channel, '\n');
            link_reply(&req, AOS_LINK_END);
            return;
        }
        if (sequence > AOS_CHILD_GENERATIONS - AOS_TILE_PROBES) goto reject;
#ifdef CM5_AUTH
        if (keys.mode == AOS_LINK_STENCIL) {
            if (!aos_link_stencil_admit(&history, &req)) goto reject;
        } else
#endif
        if (!aos_link_admit(&history, &req)) goto reject;
        tile.offset = req.offset;
        tile.count = req.count;
        for (unsigned i = 0; i < req.count; ++i)
            link_input[req.offset + i] = req.input[i];
        run_generation(AOS_TILE_PROBES + sequence);
        if (tile.failure) {
            serial_log_puts(&log_channel, "CM5_FAILED_TILE_REVOKED\n");
#ifdef AGENTOS_TILE_NET
            link_reply(&req, AOS_LINK_FAILED);
#endif
            fail(tile.failure);
            return;
        }
        /* Only publish after the generation's allocation pool is revoked. */
        begin_numeric_row(AOS_LINK_RESULT);
        decimal(sequence++);
        serial_log_putc(&log_channel, ' ');
        decimal(req.map);
        serial_log_putc(&log_channel, ' ');
        decimal(req.offset);
        serial_log_putc(&log_channel, ' ');
        for (unsigned i = 0; i < req.count; ++i) {
            uint32_t v = link_output[req.offset + i];
            if (v > 255) fail("[child-spawn-parent] FAIL invalid stencil byte\n");
            serial_log_putc(&log_channel, digits[v >> 4]);
            serial_log_putc(&log_channel, digits[v & 15]);
        }
        serial_log_putc(&log_channel, '\n');
        link_reply(&req, AOS_LINK_OK);
        continue;
reject:
        if (++denied > 4) fail("[child-spawn-parent] FAIL link denial limit\n");
        serial_log_puts(&log_channel, AOS_LINK_DENIED "\n");
        link_reply(&req, AOS_LINK_REJECT);
    }
}
