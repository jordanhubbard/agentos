/* SPDX-License-Identifier: BSD-2-Clause */
#pragma once
#include "contracts/net_virt_contract.h"
#include "system_desc.h"
#include <platform/net_virt_pump.h>

extern int agentos_pd_net_attach(void *, uintptr_t, uint32_t, uint32_t, uint8_t *, uint32_t *);
static aos_net_virt_client_t queues;
#ifdef CM5_AUTH
extern int tile_verify(const uint8_t *, const void *, size_t, const uint8_t *);
extern void tile_sign(const uint8_t *, const void *, size_t, uint8_t *);
static struct aos_link_keys keys;
static uint32_t transport_number;
static unsigned rejected;
#endif
_Static_assert(PD_CNODE_SLOT_NET_VIRT_EP < AOS_CHILD_SPAWN_SELF_CNODE_SLOT &&
               PD_CNODE_SLOT_NET_VIRT_NOTIFY < AOS_CHILD_SPAWN_SELF_CNODE_SLOT &&
               PD_CNODE_SLOT_NATIVE_NET_WAIT < AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
               "network caps overlap child resources");

static void link_attach(void)
{
    uint8_t mac[6];
    uint32_t hw;
    void *page = (void *)(AOS_NET_SHMEM_VA + AOS_NET_NATIVE_CLIENT * AOS_NET_CLIENT_STRIDE);
    if (agentos_pd_net_attach(page, PD_CNODE_SLOT_NET_VIRT_EP, AOS_NET_NATIVE_CLIENT,
                              NET_VIRT_SLOT_NATIVE, mac, &hw) || hw != NET_VIRT_HW_NET_PD)
        fail("[child-spawn-parent] FAIL net attach\n");
    for (unsigned i = 0; i < 6; ++i)
        if (mac[i] != aos_to_board[i]) fail("[child-spawn-parent] FAIL net address\n");
    aos_net_client_bind(page, 0, &queues);
#ifdef CM5_AUTH
    serial_log_puts(&log_channel, "CM5_BOOTSTRAP\n");
    link_serial_read((uint8_t *)&keys, sizeof(keys));
    if (!aos_link_boot_valid(&keys)) fail("[child-spawn-parent] FAIL bootstrap\n");
#endif
}

static void read_request(struct aos_link_request *frame)
{
    for (;;) {
        aos_net_buff_desc_t b;
        if (aos_net_queue_dequeue(queues.rx_active, queues.capacity, &b)) {
            seL4_Word badge;
            seL4_Wait(PD_CNODE_SLOT_NATIVE_NET_WAIT, &badge);
            if (badge != NET_VIRT_NATIVE_WAKE_BADGE)
                fail("[child-spawn-parent] FAIL net notification\n");
            continue;
        }
        if (!aos_net_buffer_valid(b.io_or_offset, b.len))
            fail("[child-spawn-parent] FAIL net buffer\n");
        const uint8_t *p = queues.rx_data + b.io_or_offset;
#ifdef CM5_AUTH
        struct aos_signed_request packet;
        void *copy = &packet;
        const unsigned bytes = sizeof(packet);
#else
        void *copy = frame;
        const unsigned bytes = sizeof(*frame);
#endif
        int valid = b.len == sizeof(aos_to_board) + bytes;
        for (unsigned i = 0; valid && i < sizeof(aos_to_board); ++i)
            valid = p[i] == aos_to_board[i];
        if (valid) __builtin_memcpy(copy, p + sizeof(aos_to_board), bytes);
        b.len = 0;
        if (aos_net_queue_enqueue(queues.rx_free, queues.capacity, b))
            fail("[child-spawn-parent] FAIL net return\n");
        seL4_Signal(PD_CNODE_SLOT_NET_VIRT_NOTIFY);
#ifdef CM5_AUTH
        /* Only inspect the immutable private copy after returning RX ownership. */
        if (valid) {
            if (packet.domain != AOS_SIGN_REQUEST || packet.slot != keys.slot ||
                transport_number == UINT32_MAX || packet.number != transport_number + 1 ||
                !tile_verify(keys.peer, &packet, sizeof(packet) - sizeof(packet.signature),
                             packet.signature)) {
                if (rejected < 8) {
                    ++rejected;
                    serial_log_puts(&log_channel, "CM5_UNAUTHENTICATED\n");
                }
                continue;
            }
            ++transport_number;
            *frame = packet.body;
        }
#endif
        if (valid) return;
        serial_log_puts(&log_channel, "CM5_DROP\n");
    }
}

static void link_reply(const struct aos_link_request *req, unsigned status)
{
    struct aos_link_response body = {AOS_LINK_MAGIC, status, req->sequence,
                                    req->map, req->offset, req->count, {0}};
    if (status == AOS_LINK_OK)
        for (unsigned i = 0; i < req->count; ++i)
            body.output[i] = link_output[req->offset + i];
#ifdef CM5_AUTH
#ifdef CM5_TEST_WRONG_RESULT
    /* Disposable signed fault image only. Corrupt the last active byte
     * after computation but before signing the Ethernet response. */
    if (status == AOS_LINK_OK && keys.slot == 2 && req->map == 5 &&
        req->offset == 192 && req->count == AOS_LINK_WORDS)
        body.output[AOS_LINK_WORDS - 1] ^= 1;
#endif
    struct aos_signed_response rep = {AOS_SIGN_RESPONSE, keys.slot, transport_number, body, {0}};
    tile_sign(keys.seed, &rep, sizeof(rep) - sizeof(rep.signature), rep.signature);
    if (status == AOS_LINK_END || status == AOS_LINK_FAILED ||
        status == AOS_LINK_RETIRED)
        for (unsigned i = 0; i < sizeof(keys.seed); ++i)
            ((volatile uint8_t *)keys.seed)[i] = 0;
#else
    struct aos_link_response rep = body;
#endif
    aos_net_buff_desc_t b;
    if (aos_net_queue_dequeue(queues.tx_free, queues.capacity, &b) ||
        !aos_net_buffer_valid(b.io_or_offset, sizeof(aos_to_gateway) + sizeof(rep)))
        fail("[child-spawn-parent] FAIL net TX buffer\n");
    uint8_t *p = queues.tx_data + b.io_or_offset;
    __builtin_memcpy(p, aos_to_gateway, sizeof(aos_to_gateway));
    __builtin_memcpy(p + sizeof(aos_to_gateway), &rep, sizeof(rep));
    b.len = sizeof(aos_to_gateway) + sizeof(rep);
    if (aos_net_queue_enqueue(queues.tx_active, queues.capacity, b))
        fail("[child-spawn-parent] FAIL net TX publish\n");
    seL4_Signal(PD_CNODE_SLOT_NET_VIRT_NOTIFY);
}
