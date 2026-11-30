#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <platform/vnet.h>
#include "configs/vnet/routed-pair.h"

static aos_vnet_t v;
static aos_vnet_config_t cfg;
static uint8_t *region;
static aos_net_virt_client_t q[AOS_NET_QUEUE_CLIENTS];
static uint8_t frame[128];
static void put16(uint8_t *p, unsigned x) { p[0] = x >> 8; p[1] = x; }
static void put32(uint8_t *p, uint32_t x)
{
    put16(p, x >> 16); put16(p + 2, x);
}
static unsigned sum(const uint8_t *p, unsigned n)
{
    unsigned s = 0;
    for (unsigned i = 0; i < n; i += 2) s += ((unsigned)p[i] << 8) + p[i+1];
    while (s >> 16) s = (s & 65535) + (s >> 16);
    return s;
}
static void fix_ip(void)
{
    put16(frame + 24, 0); put16(frame + 24, (~sum(frame + 14, 20)) & 65535);
}
static void reset(void)
{
    cfg = aos_vnet_boot_config;
    /* Third leg belongs to a different VNET with an overlapping address. */
    cfg.nics[2] = cfg.nics[1]; cfg.nics[2].domain = 1;
    cfg.routes[2] = cfg.routes[1]; cfg.routes[2].domain = 1; cfg.routes[2].nic = 2;
    assert(aos_vnet_init(&v, &cfg) == 0);
    for (unsigned i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
        aos_net_client_bind(region, i, &q[i]);
        aos_net_client_init_buffers(&q[i]);
        assert(aos_vnet_attach(&v, i, &q[i]) == 0);
    }
    memset(frame, 0, sizeof(frame));
}
static void packet(uint32_t dst)
{
    const aos_vnet_nic_t *n = &cfg.nics[0];
    memset(frame, 0, sizeof(frame));
    memcpy(frame, n->router_mac, 6); memcpy(frame + 6, n->mac, 6);
    put16(frame + 12, 0x0800);
    frame[14] = 0x45; put16(frame + 16, 36); frame[22] = 64; frame[23] = 17;
    put32(frame + 26, n->address); put32(frame + 30, dst);
    for (unsigned i = 34; i < 50; i++) frame[i] = (uint8_t)(i * 7);
    fix_ip();
}
static void send_from(unsigned nic, unsigned len)
{
    aos_net_buff_desc_t b;
    assert(aos_net_queue_dequeue(q[nic].tx_free, q[nic].capacity, &b) == 0);
    memcpy(q[nic].tx_data + b.io_or_offset, frame, len);
    b.len = len;
    assert(aos_net_queue_enqueue(q[nic].tx_active, q[nic].capacity, b) == 0);
}
static aos_net_buff_desc_t receive(unsigned nic)
{
    aos_net_buff_desc_t b;
    assert(aos_net_queue_dequeue(q[nic].rx_active, q[nic].capacity, &b) == 0);
    return b;
}
static void expect_drop(unsigned len)
{
    send_from(0, len);
    assert(aos_vnet_pump(&v) == 0);
    for (unsigned i = 0; i < AOS_NET_QUEUE_CLIENTS; i++)
        assert(aos_net_queue_length(q[i].rx_active) == 0);
    assert(aos_net_queue_length(q[0].tx_free) == AOS_NET_CAPACITY);
}
static void test_forward(void)
{
    reset(); packet(cfg.nics[1].address); send_from(0, 60);
    assert(aos_vnet_pump(&v) == 1);
    aos_net_buff_desc_t b = receive(1);
    const uint8_t *p = q[1].rx_data + b.io_or_offset;
    assert(b.len == 50 && p[22] == 63 && sum(p + 14, 20) == 65535);
    assert(!memcmp(p, cfg.nics[1].mac, 6));
    assert(!memcmp(p + 6, cfg.nics[1].router_mac, 6));
    assert(!memcmp(p + 26, frame + 26, 24));
    assert(aos_net_queue_length(q[0].rx_active) == 0);
    assert(aos_net_queue_length(q[2].rx_active) == 0);
    assert(aos_net_queue_length(q[0].tx_free) == AOS_NET_CAPACITY);
    /* Reverse traffic uses a separate route and source identity. */
    memcpy(frame, cfg.nics[1].router_mac, 6); memcpy(frame + 6, cfg.nics[1].mac, 6);
    put32(frame + 26, cfg.nics[1].address); put32(frame + 30, cfg.nics[0].address);
    fix_ip(); send_from(1, 50); assert(aos_vnet_pump(&v) == 1);
    b = receive(0); p = q[0].rx_data + b.io_or_offset;
    assert(!memcmp(p, cfg.nics[0].mac, 6) && p[22] == 63);
    reset(); packet(cfg.nics[1].address);
    frame[20] = 0x20; fix_ip(); /* ordinary first fragment */
    send_from(0, 50); assert(aos_vnet_pump(&v) == 1);
    b = receive(1); p = q[1].rx_data + b.io_or_offset;
    assert(p[20] == 0x20 && p[22] == 63 && sum(p + 14, 20) == 65535);
}
static void test_arp(void)
{
    reset();
    memset(frame, 255, 6); memcpy(frame + 6, cfg.nics[0].mac, 6);
    put16(frame + 12, 0x0806); put16(frame + 14, 1); put16(frame + 16, 0x0800);
    frame[18] = 6; frame[19] = 4; put16(frame + 20, 1);
    memcpy(frame + 22, cfg.nics[0].mac, 6);
    put32(frame + 28, cfg.nics[0].address); put32(frame + 38, cfg.nics[0].gateway);
    send_from(0, 60); assert(aos_vnet_pump(&v) == 1);
    aos_net_buff_desc_t b = receive(0);
    const uint8_t *p = q[0].rx_data + b.io_or_offset;
    assert(b.len == 42 && p[21] == 2);
    assert(!memcmp(p, cfg.nics[0].mac, 6));
    assert(!memcmp(p + 6, cfg.nics[0].router_mac, 6));
    assert(!memcmp(p + 22, cfg.nics[0].router_mac, 6));
    uint8_t ip[4]; put32(ip, cfg.nics[0].gateway); assert(!memcmp(p + 28, ip, 4));
    assert(!memcmp(p + 32, cfg.nics[0].mac, 6));
    put32(ip, cfg.nics[0].address); assert(!memcmp(p + 38, ip, 4));
    put32(frame + 38, cfg.nics[1].gateway); expect_drop(60);
    put32(frame + 38, cfg.nics[0].gateway); frame[19] = 16; expect_drop(60);
    frame[19] = 4; frame[22] ^= 1; expect_drop(60);
}
static void test_validation(void)
{
    reset(); packet(cfg.nics[1].address); expect_drop(13);
    packet(cfg.nics[1].address); expect_drop(33);
    packet(cfg.nics[1].address); expect_drop(49);
    packet(cfg.nics[1].address); frame[6] ^= 2; expect_drop(60);
    packet(cfg.nics[1].address); frame[0] ^= 2; expect_drop(60);
    packet(cfg.nics[1].address); frame[22] = 1; fix_ip(); expect_drop(60);
    packet(cfg.nics[1].address); frame[22] = 0; fix_ip(); expect_drop(60);
    packet(cfg.nics[1].address); frame[24] ^= 1; expect_drop(60);
    packet(cfg.nics[1].address); frame[26] ^= 1; fix_ip(); expect_drop(60);
    packet(cfg.nics[1].address); put16(frame + 16, 19); fix_ip(); expect_drop(60);
    packet(cfg.nics[1].address); frame[14] = 0x46; expect_drop(60);
    packet(cfg.nics[1].address); frame[12] = 0x86; frame[13] = 0xdd; expect_drop(60);
    packet(cfg.nics[1].address); frame[20] = 0x80; fix_ip(); expect_drop(60);
    packet(0xe0000001); expect_drop(60);
    packet(0x7f000001); expect_drop(60);
    packet(cfg.nics[0].address); expect_drop(60); /* no reflection */
    packet(0x0a280002); expect_drop(60); /* no route */
    /* A packet in the other domain cannot use domain zero's route. */
    packet(cfg.nics[0].address);
    memcpy(frame, cfg.nics[2].router_mac, 6); memcpy(frame + 6, cfg.nics[2].mac, 6);
    put32(frame + 26, cfg.nics[2].address); fix_ip(); send_from(2, 60);
    assert(aos_vnet_pump(&v) == 0);
}
static void test_routes(void)
{
    reset();
    /* /0 -> source NIC would drop; the /32 must win regardless of order. */
    cfg.routes[3] = (aos_vnet_route_t){1, 0, 0, 0, 0};
    assert(aos_vnet_init(&v, &cfg) == 0);
    for (unsigned i = 0; i < 3; i++) assert(aos_vnet_attach(&v, i, &q[i]) == 0);
    packet(cfg.nics[1].address); send_from(0, 60); assert(aos_vnet_pump(&v) == 1);
    /* Selected detached next hop must not fall back to a less specific route. */
    reset(); v.attached[1] = 0; packet(cfg.nics[1].address); expect_drop(60);
    reset(); cfg.routes[0].nic = 2; assert(aos_vnet_init(&v, &cfg) == -1);
    assert(!v.attached[0] && v.config.version == 0);
    reset(); cfg.routes[0].prefix_length = 33; assert(aos_vnet_init(&v, &cfg) == -1);
    reset(); cfg.routes[0].prefix_length = 24; assert(aos_vnet_init(&v, &cfg) == -1);
    reset(); cfg.routes[3] = cfg.routes[0]; assert(aos_vnet_init(&v, &cfg) == -1);
    reset(); cfg.nics[0].domain = AOS_VNET_MAX_DOMAINS; assert(aos_vnet_init(&v, &cfg) == -1);
    reset(); cfg.nics[0].mac[0] = 1; assert(aos_vnet_init(&v, &cfg) == -1);
    reset(); cfg.nics[1].address = cfg.nics[0].address; assert(aos_vnet_init(&v, &cfg) == -1);
    reset(); cfg.version++; assert(aos_vnet_init(&v, &cfg) == -1);
    reset(); assert(aos_vnet_attach(&v, 0, &q[0]) == -1);
    assert(aos_vnet_attach(&v, AOS_NET_QUEUE_CLIENTS, &q[0]) == -1);
    assert(aos_vnet_init(&v, NULL) == -1 && !v.attached[0]);
    cfg = (aos_vnet_config_t){ .version = AOS_VNET_VERSION };
    assert(aos_vnet_init(&v, &cfg) == 0);
    assert(aos_vnet_attach(&v, 0, &q[0]) == -1);
    assert(aos_vnet_pump(&v) == 0);
}
static void test_queues(void)
{
    reset(); packet(cfg.nics[1].address);
    q[1].rx_free->head = q[1].rx_free->tail; expect_drop(60);
    reset(); packet(cfg.nics[1].address);
    q[1].rx_active->tail = AOS_NET_CAPACITY; send_from(0, 60);
    assert(aos_vnet_pump(&v) == 0);
    assert(aos_net_queue_length(q[1].rx_free) == AOS_NET_CAPACITY);
    reset(); packet(cfg.nics[1].address);
    q[0].tx_active->tail = AOS_NET_CAPACITY + 1;
    assert(aos_vnet_pump(&v) == 0 && q[0].tx_active->head == 0);
    reset(); packet(cfg.nics[1].address);
    q[0].tx_free->buffers[0].io_or_offset = UINT64_MAX;
    /* Inject directly; send_from intentionally forms only valid pointers. */
    aos_net_buff_desc_t bad = { .io_or_offset = UINT64_MAX, .len = 60 };
    assert(aos_net_queue_enqueue(q[0].tx_active, q[0].capacity, bad) == 0);
    assert(aos_vnet_pump(&v) == 0 && aos_net_queue_length(q[1].rx_active) == 0);
    bad.io_or_offset = 1; assert(aos_net_queue_enqueue(q[0].tx_active, q[0].capacity, bad) == 0);
    bad.io_or_offset = 0; bad.len = AOS_NET_BUFFER_SIZE + 1;
    assert(aos_net_queue_enqueue(q[0].tx_active, q[0].capacity, bad) == 0);
    assert(aos_vnet_pump(&v) == 0);
    reset(); packet(cfg.nics[1].address);
    q[1].rx_free->buffers[0].io_or_offset = UINT64_MAX;
    send_from(0, 60); assert(aos_vnet_pump(&v) == 0);
    send_from(0, 60); assert(aos_vnet_pump(&v) == 1); /* recovery */
    reset(); packet(cfg.nics[1].address);
    q[0].tx_active->head = q[0].tx_active->tail = UINT16_MAX;
    send_from(0, 60); assert(aos_vnet_pump(&v) == 1); /* cursor wrap */
    reset(); packet(cfg.nics[1].address);
    q[1].rx_free->tail = AOS_NET_CAPACITY + 1; expect_drop(60);
    /* Largest accepted frame exercises the private snapshot and RX bounds. */
    reset(); packet(cfg.nics[1].address);
    put16(frame + 16, AOS_NET_BUFFER_SIZE - 14); fix_ip();
    aos_net_buff_desc_t tx;
    assert(aos_net_queue_dequeue(q[0].tx_free, q[0].capacity, &tx) == 0);
    uint8_t *data = q[0].tx_data + tx.io_or_offset;
    memcpy(data, frame, 50);
    for (unsigned i = 50; i < AOS_NET_BUFFER_SIZE; i++) data[i] = (uint8_t)i;
    tx.len = AOS_NET_BUFFER_SIZE;
    assert(aos_net_queue_enqueue(q[0].tx_active, q[0].capacity, tx) == 0);
    assert(aos_vnet_pump(&v) == 1);
    aos_net_buff_desc_t rx = receive(1);
    assert(rx.len == AOS_NET_BUFFER_SIZE);
    assert(!memcmp(q[1].rx_data + rx.io_or_offset + 34, data + 34,
                   AOS_NET_BUFFER_SIZE - 34));
}
int main(void)
{
    region = calloc(AOS_NET_QUEUE_CLIENTS, AOS_NET_CLIENT_STRIDE);
    assert(region);
    test_forward(); test_arp(); test_validation(); test_routes(); test_queues();
    free(region);
    puts("PASS: VNET routing, ARP, domains, validation, queue bounds and recovery");
    return 0;
}
