#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "../../services/net-service/net_pd.c"
#include "virtio_blk.h"

static uint8_t net_shmem[NETPD_SHMEM_TOTAL];

static int check(int condition, const char *name)
{
    printf("%s - %s\n", condition ? "ok" : "not ok", name);
    return condition ? 0 : 1;
}

static uint32_t open_client(uint32_t iface_id)
{
    sel4_msg_t req = {0};
    sel4_msg_t rep = {0};

    req.opcode = MSG_NET_OPEN;
    req.length = 4u;
    data_wr32(req.data, 0, iface_id);
    if (net_pd_dispatch_one(0u, &req, &rep) != SEL4_ERR_OK) {
        return NET_MAX_CLIENTS;
    }
    return data_rd32(rep.data, 4);
}

static int receive_frame(uint32_t handle, uint32_t len, uint32_t *off)
{
    sel4_msg_t req = {0}, rep = {0};
    req.opcode = MSG_NET_RECV;
    req.length = 8u;
    data_wr32(req.data, 0, handle);
    data_wr32(req.data, 4, NET_MAX_FRAME_BYTES);
    if (net_pd_dispatch_one(0u, &req, &rep) != SEL4_ERR_OK ||
        rep.length != 12u || data_rd32(rep.data, 4) != len)
        return 0;
    *off = data_rd32(rep.data, 8);
    return *off <= NETPD_SHMEM_TOTAL - len;
}

/* An RX IRQ may run between the reply and net_virt's first load. */
static int borrowed_frame(void)
{
    net_pd_test_init();
    uint32_t h = open_client(0u), a, b;
    if (h >= NET_MAX_CLIENTS) return 0;
    uint8_t one[65] = {0}, two[66] = {0};
    memcpy(one, clients[h].mac, 6);
    memcpy(two, clients[h].mac, 6);
    one[60] = 1;
    two[60] = 2;
    if (!net_host_deliver(one, sizeof(one)) ||
        !receive_frame(h, sizeof(one), &a) ||
        !net_host_deliver(two, sizeof(two)) ||
        memcmp(net_shmem + a, one, sizeof(one)) ||
        !receive_frame(h, sizeof(two), &b) ||
        memcmp(net_shmem + b, two, sizeof(two)) ||
        !receive_frame(h, 0, &b))
        return 0;
    volatile netpd_ring_t *ring = slot_ring(clients[h].shmem_slot);
    return !ring->rx_head && !ring->rx_tail && !ring->rx_drops;
}

static int borrowed_under_pressure(void)
{
    net_pd_test_init();
    uint32_t h = open_client(0u), off = 0;
    if (h >= NET_MAX_CLIENTS) return 0;
    uint8_t packet[NET_MAX_FRAME_BYTES] = {0};
    memcpy(packet, clients[h].mac, 6);
    volatile netpd_ring_t *ring = slot_ring(clients[h].shmem_slot);
    const unsigned capacity = NETPD_SLOT_DATA_SIZE / (sizeof(packet) + 2u);
    for (unsigned i = 0; i < capacity; ++i) {
        packet[60] = (uint8_t)i;
        if (!net_host_deliver(packet, sizeof(packet)) ||
            !receive_frame(h, sizeof(packet), &off) ||
            memcmp(net_shmem + off, packet, sizeof(packet)))
            return 0;
    }
    packet[60] = 0xff;
    if (!net_host_deliver(packet, sizeof(packet)) ||
        ring->rx_drops != 1 || clients[h].rx_errors != 1 ||
        net_shmem[off + 60] != capacity - 1 || !receive_frame(h, 0, &off))
        return 0;
    return net_host_deliver(packet, sizeof(packet)) &&
           receive_frame(h, sizeof(packet), &off) &&
           !memcmp(net_shmem + off, packet, sizeof(packet));
}

int main(void)
{
    int failed = 0;
    uint8_t frame[64] = {0};

    memset(net_shmem, 0, sizeof(net_shmem));
    net_pd_shmem_vaddr = (uintptr_t)net_shmem;
    failed += check(borrowed_frame(), "RAW reply survives RX before the consumer copies it");
    failed += check(borrowed_under_pressure(), "full RX preserves borrowed bytes and recycles after release");
    net_pd_test_init();

    uint32_t blocked = open_client(0u);
    uint32_t healthy = open_client(0u);
    if (blocked >= NET_MAX_CLIENTS || healthy >= NET_MAX_CLIENTS) {
        printf("not ok - opened two host fanout clients\n");
        printf("1..1\n");
        return 1;
    }

    for (uint32_t i = 0u; i < 6u; i++) {
        frame[i] = clients[healthy].mac[i];
    }

    volatile netpd_ring_t *blocked_ring =
        slot_ring(clients[blocked].shmem_slot);
    volatile netpd_ring_t *healthy_ring =
        slot_ring(clients[healthy].shmem_slot);
    blocked_ring->rx_head = NETPD_SLOT_DATA_SIZE;
    blocked_ring->rx_tail = 1u;

    failed += check(net_host_deliver(frame, sizeof(frame)),
                    "host descriptor remains recyclable under client backpressure");
    failed += check(blocked_ring->rx_drops == 1u &&
                    clients[blocked].rx_errors == 1u,
                    "backpressured client records an isolated RX drop");
    failed += check(healthy_ring->rx_head == sizeof(frame) + 2u &&
                    healthy_ring->rx_tail == 0u,
                    "healthy client receives the same unicast frame");

    uint32_t freebsd = open_client(1u);
    if (freebsd >= NET_MAX_CLIENTS) {
        printf("not ok - opened routed FreeBSD client\n");
        printf("1..4\n");
        return 1;
    }
    volatile netpd_ring_t *freebsd_ring =
        slot_ring(clients[freebsd].shmem_slot);
    uint32_t healthy_head = healthy_ring->rx_head;
    for (uint32_t i = 0u; i < 6u; i++) {
        frame[i] = iface_mac[i];
    }
    frame[12] = 0x08u;
    frame[13] = 0x00u;
    frame[14] = 0x45u;
    frame[30] = 10u;
    frame[31] = 0u;
    frame[32] = 2u;
    frame[33] = 16u;

    failed += check(net_host_deliver(frame, sizeof(frame)) &&
                    freebsd_ring->rx_head == sizeof(frame) + 2u &&
                    healthy_ring->rx_head == healthy_head,
                    "QEMU host-forwarded IPv4 reaches only its assigned client");
    const uint8_t *freebsd_frame =
        net_shmem + NETPD_SLOT_OFFSET(clients[freebsd].shmem_slot) +
        NETPD_SLOT_HDR_SIZE + 2u;
    failed += check(memcmp(freebsd_frame, clients[freebsd].mac, 6u) == 0,
                    "QEMU IPv4 demux rewrites the selected virtual MAC");

    uint8_t arp_request[42] = {0};
    memset(arp_request, 0xff, 6u);
    arp_request[12] = 0x08u;
    arp_request[13] = 0x06u;
    arp_request[14] = 0x00u;
    arp_request[15] = 0x01u;
    arp_request[16] = 0x08u;
    arp_request[17] = 0x00u;
    arp_request[18] = 6u;
    arp_request[19] = 4u;
    arp_request[20] = 0x00u;
    arp_request[21] = 0x01u;
    arp_request[38] = 10u;
    arp_request[39] = 0u;
    arp_request[40] = 2u;
    arp_request[41] = 16u;
    uint32_t freebsd_before_request = freebsd_ring->rx_head;
    uint32_t healthy_before_request = healthy_ring->rx_head;
    failed += check(net_host_deliver(arp_request, sizeof(arp_request)) &&
                    freebsd_ring->rx_head ==
                        freebsd_before_request + sizeof(arp_request) + 2u &&
                    healthy_ring->rx_head == healthy_before_request,
                    "QEMU ARP request reaches only its target-IP client");
    const uint8_t *freebsd_request =
        net_shmem + NETPD_SLOT_OFFSET(clients[freebsd].shmem_slot) +
        NETPD_SLOT_HDR_SIZE + freebsd_before_request + 2u;
    failed += check(memcmp(freebsd_request, arp_request,
                           sizeof(arp_request)) == 0,
                    "QEMU ARP request preserves broadcast and empty target");
    uint8_t *freebsd_tx =
        net_shmem + NETPD_SLOT_OFFSET(clients[freebsd].shmem_slot) +
        NET_SVC_TX_OFFSET;
    memset(freebsd_tx, 0xa5, NET_SVC_MAX_FRAME_BYTES);
    failed += check(memcmp(freebsd_request, arp_request,
                           sizeof(arp_request)) == 0,
                    "raw TX staging cannot overwrite queued RX frames");

    uint8_t arp_reply[42] = {0};
    memcpy(arp_reply, iface_mac, 6u);
    arp_reply[12] = 0x08u;
    arp_reply[13] = 0x06u;
    arp_reply[14] = 0x00u;
    arp_reply[15] = 0x01u;
    arp_reply[16] = 0x08u;
    arp_reply[17] = 0x00u;
    arp_reply[18] = 6u;
    arp_reply[19] = 4u;
    arp_reply[20] = 0x00u;
    arp_reply[21] = 0x02u;
    memcpy(arp_reply + 32u, iface_mac, 6u);
    arp_reply[38] = 10u;
    arp_reply[39] = 0u;
    arp_reply[40] = 2u;
    arp_reply[41] = 16u;
    uint32_t freebsd_before_arp = freebsd_ring->rx_head;
    uint32_t healthy_before_arp = healthy_ring->rx_head;
    failed += check(net_host_deliver(arp_reply, sizeof(arp_reply)) &&
                    freebsd_ring->rx_head ==
                        freebsd_before_arp + sizeof(arp_reply) + 2u &&
                    healthy_ring->rx_head == healthy_before_arp,
                    "QEMU ARP reply reaches only its target-IP client");
    const uint8_t *freebsd_arp =
        net_shmem + NETPD_SLOT_OFFSET(clients[freebsd].shmem_slot) +
        NETPD_SLOT_HDR_SIZE + freebsd_before_arp + 2u;
    failed += check(memcmp(freebsd_arp, clients[freebsd].mac, 6u) == 0 &&
                    memcmp(freebsd_arp + 32u, clients[freebsd].mac, 6u) == 0,
                    "QEMU ARP demux rewrites Ethernet and target identities");

    uint8_t arp[42] = {0};
    for (uint32_t i = 0u; i < 6u; i++) {
        arp[6u + i] = clients[freebsd].mac[i];
        arp[22u + i] = clients[freebsd].mac[i];
    }
    arp[12] = 0x08u;
    arp[13] = 0x06u;
    arp[14] = 0x00u;
    arp[15] = 0x01u;
    arp[16] = 0x08u;
    arp[17] = 0x00u;
    arp[18] = 6u;
    arp[19] = 4u;
    net_host_translate_tx(arp, sizeof(arp));
    failed += check(memcmp(arp + 6u, iface_mac, 6u) == 0 &&
                    memcmp(arp + 22u, iface_mac, 6u) == 0,
                    "QEMU egress rewrites Ethernet and ARP source identities");

    /* Host mode omits device I/O; this checks send admission and accounting.
     * A PCI binding must not be rejected merely because it uses no IRQ. */
    sel4_msg_t sent = {0};
    data_wr32(sent.data, 4, sizeof(arp));
    uint32_t tx_before = clients[healthy].tx_pkts;
    hw_present = true;
    net_host_transport.pci = true;
    failed += check(handle_net_send_nic(&clients[healthy], healthy, &sent) == SEL4_ERR_OK &&
                    clients[healthy].tx_pkts == tx_before + 1u &&
                    data_rd32(sent.data, 0) == NET_OK,
                    "initialized PCI NIC accepts a bounded raw send");

    /* Retire a client with unread RX, then reuse the driver slot more times
     * than the handle table can hold. A peer's pending data must survive. */
    uint32_t peer_head = freebsd_ring->rx_head;
    uint32_t old_slot = clients[healthy].shmem_slot;
    int lifecycle_ok = 1;
    for (uint32_t cycle = 0u; cycle < NET_MAX_CLIENTS * 2u; cycle++) {
        sel4_msg_t close_req = {0}, close_rep = {0};
        close_req.opcode = MSG_NET_CLOSE;
        close_req.length = 4u;
        data_wr32(close_req.data, 0u, healthy);
        if (net_pd_dispatch_one(0u, &close_req, &close_rep) != SEL4_ERR_OK ||
            data_rd32(close_rep.data, 0u) != NET_OK ||
            slot_ring(old_slot)->magic != 0u) {
            lifecycle_ok = 0;
            break;
        }
        healthy = open_client(0u);
        if (healthy >= NET_MAX_CLIENTS ||
            clients[healthy].shmem_slot != old_slot ||
            slot_ring(old_slot)->rx_head != 0u ||
            slot_ring(old_slot)->rx_tail != 0u || active_clients != 3u ||
            freebsd_ring->rx_head != peer_head) {
            lifecycle_ok = 0;
            break;
        }
        slot_ring(old_slot)->rx_head = sizeof(frame) + 2u;
    }
    failed += check(lifecycle_ok,
                    "raw close/reopen retires pending RX without leaking slots or changing peers");

    /* A synchronous RAW poll can race an IRQ. A register array records
     * writes. It does not model an interrupt controller or physical DMA. */
    static _Alignas(16) uint8_t dma[AGENTOS_NET_HOST_DMA_SIZE];
    static uint32_t registers[128];
    net_pd_dma_vaddr = (uintptr_t)dma;
    net_host_transport = (aos_virtio_host_t){.registers=(volatile uint8_t *)registers};
    volatile net_host_used_t *used = net_host_used(AGENTOS_NET_HOST_RX_USED_OFF);
    used->ring[0].id = 0;
    used->ring[0].len = AGENTOS_NET_HOST_HEADER_SIZE + sizeof(frame);
    used->idx = 1;
    registers[VIRTIO_MMIO_INTERRUPT_STATUS/4] = 1;
    failed += check(net_host_poll_rx() == 1 && net_host_rx_used == 1 &&
                    registers[VIRTIO_MMIO_INTERRUPT_ACK/4] == 0,
                    "RAW polling consumes a frame without acknowledging the IRQ");

    used->ring[1].id = 1;
    used->ring[1].len = AGENTOS_NET_HOST_HEADER_SIZE + sizeof(frame);
    used->idx = 2;
    failed += check(net_host_irq_rx() == 1 && net_host_rx_used == 2 &&
                    registers[VIRTIO_MMIO_INTERRUPT_ACK/4] == 1,
                    "IRQ servicing acknowledges the observed cause and drains RX");
    printf("1..17\n");
    return failed == 0 ? 0 : 1;
}
