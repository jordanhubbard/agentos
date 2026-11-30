#include <platform/vnet.h>

static void copy(uint8_t *d, const uint8_t *s, uint32_t n)
{
    while (n--) *d++ = *s++;
}
static int equal(const uint8_t *a, const uint8_t *b, uint32_t n)
{
    while (n--) if (*a++ != *b++) return 0;
    return 1;
}
static uint16_t get16(const uint8_t *p)
{
    return (uint16_t)((uint16_t)p[0] << 8 | p[1]);
}
static uint32_t get32(const uint8_t *p)
{
    return (uint32_t)get16(p) << 16 | get16(p + 2);
}
static void put16(uint8_t *p, uint16_t x)
{
    p[0] = (uint8_t)(x >> 8); p[1] = (uint8_t)x;
}
static uint32_t mask(uint32_t bits)
{
    return bits ? UINT32_MAX << (32u - bits) : 0u;
}
static uint16_t checksum(const uint8_t *p, uint32_t n)
{
    uint32_t sum = 0;
    for (uint32_t i = 0; i < n; i += 2) sum += get16(p + i);
    while (sum >> 16) sum = (sum & 65535u) + (sum >> 16);
    return (uint16_t)~sum;
}
static int unicast(const uint8_t *m)
{
    static const uint8_t zero[6];
    return !(m[0] & 1u) && !equal(m, zero, 6);
}
static int ipv4(uint32_t ip)
{
    return (ip >> 24) != 0u && (ip >> 24) != 127u && (ip >> 24) < 224u;
}
int aos_vnet_init(aos_vnet_t *v, const aos_vnet_config_t *c)
{
    if (!v) return -1;
    *v = (aos_vnet_t){0};
    if (!c) return -1;
    if (c->version != AOS_VNET_VERSION) return -1;
    for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
        const aos_vnet_nic_t *n = &c->nics[i];
        if (n->enabled > 1u) return -1;
        if (!n->enabled) continue;
        if (n->domain >= AOS_VNET_MAX_DOMAINS || !ipv4(n->address) ||
            !ipv4(n->gateway) || n->address == n->gateway ||
            !unicast(n->mac) || !unicast(n->router_mac) ||
            equal(n->mac, n->router_mac, 6)) return -1;
        for (uint32_t j = 0; j < i; j++) {
            const aos_vnet_nic_t *p = &c->nics[j];
            if (p->enabled && p->domain == n->domain &&
                (p->address == n->address || p->address == n->gateway ||
                 p->gateway == n->address || equal(p->mac, n->mac, 6))) return -1;
        }
    }
    for (uint32_t i = 0; i < AOS_VNET_MAX_ROUTES; i++) {
        const aos_vnet_route_t *r = &c->routes[i];
        if (r->enabled > 1u) return -1;
        if (!r->enabled) continue;
        if (r->domain >= AOS_VNET_MAX_DOMAINS || r->prefix_length > 32u ||
            r->nic >= AOS_NET_QUEUE_CLIENTS || !c->nics[r->nic].enabled ||
            c->nics[r->nic].domain != r->domain ||
            (r->prefix & mask(r->prefix_length)) != r->prefix) return -1;
        for (uint32_t j = 0; j < i; j++) {
            const aos_vnet_route_t *p = &c->routes[j];
            if (p->enabled && p->domain == r->domain &&
                p->prefix == r->prefix && p->prefix_length == r->prefix_length) return -1;
        }
    }
    v->config = *c;
    return 0;
}
int aos_vnet_attach(aos_vnet_t *v, uint32_t nic, const aos_net_virt_client_t *q)
{
    aos_net_virt_t check = {0};
    if (!v || nic >= AOS_NET_QUEUE_CLIENTS || !v->config.nics[nic].enabled ||
        v->attached[nic] || aos_net_virt_add_client(&check, q)) return -1;
    v->queues[nic] = *q;
    v->attached[nic] = 1;
    return 0;
}
static int deliver(aos_net_virt_client_t *q, const uint8_t *p, uint16_t len)
{
    aos_net_buff_desc_t b;
    if (aos_net_queue_length(q->rx_active) >= q->capacity ||
        aos_net_queue_dequeue(q->rx_free, q->capacity, &b)) return 0;
    if (!aos_net_buffer_valid(b.io_or_offset, len)) return 0;
    copy(q->rx_data + b.io_or_offset, p, len);
    b.len = len;
    if (!aos_net_queue_enqueue(q->rx_active, q->capacity, b)) return 1;
    b.len = 0;
    (void)aos_net_queue_enqueue(q->rx_free, q->capacity, b);
    return 0;
}
static int route(aos_vnet_t *v, uint32_t src, uint8_t *p, uint16_t len)
{
    const aos_vnet_nic_t *n = &v->config.nics[src];
    static const uint8_t broadcast[6] = {255,255,255,255,255,255};
    if (len < 14u || !equal(p + 6, n->mac, 6)) return 0;
    if (get16(p + 12) == 0x0806u) {
        /* Only answer a well-formed request for this leg's own gateway. */
        if (len < 42u || (!equal(p, broadcast, 6) && !equal(p, n->router_mac, 6)) ||
            get16(p + 14) != 1u || get16(p + 16) != 0x0800u ||
            p[18] != 6u || p[19] != 4u || get16(p + 20) != 1u ||
            !equal(p + 22, n->mac, 6) || get32(p + 28) != n->address ||
            get32(p + 38) != n->gateway) return 0;
        copy(p, n->mac, 6); copy(p + 6, n->router_mac, 6);
        put16(p + 20, 2);
        copy(p + 32, p + 22, 10); /* sender MAC/IP -> target */
        copy(p + 22, n->router_mac, 6);
        p[28] = (uint8_t)(n->gateway >> 24); p[29] = (uint8_t)(n->gateway >> 16);
        p[30] = (uint8_t)(n->gateway >> 8); p[31] = (uint8_t)n->gateway;
        return deliver(&v->queues[src], p, 42);
    }
    if (get16(p + 12) != 0x0800u || len < 34u || !equal(p, n->router_mac, 6)) return 0;
    uint8_t *ip = p + 14;
    uint32_t ihl = (uint32_t)(ip[0] & 15u) * 4u;
    /* Options require additional forwarding semantics; reject them for v1. */
    if (ip[0] != 0x45u || ihl + 14u > len || get16(ip + 2) < ihl ||
        get16(ip + 2) > len - 14u || checksum(ip, ihl) || ip[8] <= 1u ||
        get32(ip + 12) != n->address || !ipv4(get32(ip + 16))) return 0;
    /* Reserved fragment bit is invalid. Ordinary fragments retain L4 bytes. */
    if (get16(ip + 6) & 0x8000u) return 0;
    uint32_t dst = get32(ip + 16);
    const aos_vnet_route_t *best = 0;
    for (uint32_t i = 0; i < AOS_VNET_MAX_ROUTES; i++) {
        const aos_vnet_route_t *r = &v->config.routes[i];
        if (r->enabled && r->domain == n->domain &&
            (dst & mask(r->prefix_length)) == r->prefix &&
            (!best || r->prefix_length > best->prefix_length)) best = r;
    }
    if (!best || best->nic == src || !v->attached[best->nic]) return 0;
    const aos_vnet_nic_t *out = &v->config.nics[best->nic];
    copy(p, out->mac, 6); copy(p + 6, out->router_mac, 6);
    ip[8]--; put16(ip + 10, 0); put16(ip + 10, checksum(ip, ihl));
    /* Strip Ethernet padding rather than disclose unnecessary input bytes. */
    return deliver(&v->queues[best->nic], p, (uint16_t)(14u + get16(ip + 2)));
}
uint32_t aos_vnet_pump(aos_vnet_t *v)
{
    uint32_t delivered = 0;
    uint8_t packet[AOS_NET_BUFFER_SIZE];
    if (!v) return 0;
    for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
        if (!v->attached[i]) continue;
        aos_net_virt_client_t *q = &v->queues[i];
        for (uint32_t attempt = 0; attempt < q->capacity; attempt++) {
            aos_net_buff_desc_t b;
            if (aos_net_queue_dequeue(q->tx_active, q->capacity, &b)) break;
            if (!aos_net_buffer_valid(b.io_or_offset, b.len) || !b.len) continue;
            /* Snapshot hostile shared bytes once; validation and forwarding
             * must operate on the same private packet. */
            copy(packet, q->tx_data + b.io_or_offset, b.len);
            delivered += (uint32_t)route(v, i, packet, b.len);
            b.len = 0;
            (void)aos_net_queue_enqueue(q->tx_free, q->capacity, b);
        }
    }
    return delivered;
}
