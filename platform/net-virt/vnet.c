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
static int config_valid(const aos_vnet_config_t *c)
{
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
    return 0;
}
int aos_vnet_init(aos_vnet_t *v, const aos_vnet_config_t *c)
{
    if (!v) return -1;
    *v = (aos_vnet_t){0};
    if (config_valid(c)) return -1;
    v->config = *c;
    v->revision = 1;
    v->next_key = 1;
    for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
        if (!c->nics[i].enabled) continue;
        uint32_t d = c->nics[i].domain;
        if (!v->domains[d].key) {
            v->domains[d].key = v->next_key++;
            copy(v->domains[d].name, (const uint8_t *)"boot-0", 7);
            v->domains[d].name[5] = (uint8_t)('0' + d);
        }
        v->managed[i] = v->up[i] = v->start_connected[i] = 1;
    }
    for (uint32_t i = 0; i < AOS_VNET_MAX_ROUTES; i++)
        if (c->routes[i].enabled) v->route_keys[i] = v->next_key++;
    return 0;
}
int aos_vnet_attach(aos_vnet_t *v, uint32_t nic, const aos_net_virt_client_t *q)
{
    aos_net_virt_t check = {0};
    if (!v || nic >= AOS_NET_QUEUE_CLIENTS ||
        v->attached[nic] || aos_net_virt_add_client(&check, q)) return -1;
    v->queues[nic] = *q;
    v->attached[nic] = 1;
    if (v->config.nics[nic].enabled) v->up[nic] = v->start_connected[nic];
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
    if (!best || best->nic == src || !v->attached[best->nic] ||
        !v->up[best->nic]) return 0;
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
        if (!v->attached[i] || !v->managed[i]) continue;
        aos_net_virt_client_t *q = &v->queues[i];
        for (uint32_t attempt = 0; attempt < q->capacity; attempt++) {
            aos_net_buff_desc_t b;
            if (aos_net_queue_dequeue(q->tx_active, q->capacity, &b)) break;
            if (!aos_net_buffer_valid(b.io_or_offset, b.len) || !b.len) continue;
            /* Snapshot hostile shared bytes once; validation and forwarding
             * must operate on the same private packet. */
            copy(packet, q->tx_data + b.io_or_offset, b.len);
            if (v->config.nics[i].enabled && v->up[i])
                delivered += (uint32_t)route(v, i, packet, b.len);
            b.len = 0;
            (void)aos_net_queue_enqueue(q->tx_free, q->capacity, b);
        }
    }
    return delivered;
}

static int domain_slot(const aos_vnet_t *v, uint32_t key)
{
    if (!key) return -1;
    for (uint32_t i = 0; i < AOS_VNET_MAX_DOMAINS; i++)
        if (v->domains[i].key == key) return (int)i;
    return -1;
}
static int route_slot(const aos_vnet_t *v, uint32_t key)
{
    if (!key) return -1;
    for (uint32_t i = 0; i < AOS_VNET_MAX_ROUTES; i++)
        if (v->route_keys[i] == key) return (int)i;
    return -1;
}
static int name_valid(const uint8_t *p)
{
    if (!p[0]) return 0;
    for (uint32_t i = 0; i < VNET_NAME_BYTES; i++) {
        if (!p[i]) {
            for (; i < VNET_NAME_BYTES; i++) if (p[i]) return 0;
            return 1;
        }
        if (!((p[i] >= 'a' && p[i] <= 'z') || (p[i] >= 'A' && p[i] <= 'Z') ||
              (p[i] >= '0' && p[i] <= '9') || p[i] == '-' || p[i] == '_' || p[i] == '.')) return 0;
    }
    return 0;
}
static void cursor(vnet_control_reply_t *r, uint32_t n)
{
    for (uint32_t i = 0; i < 4; i++) r->data[28 + i] = (uint8_t)(n >> (i * 8));
}
static void domain_info(const aos_vnet_t *v, uint32_t d, vnet_control_reply_t *r)
{
    r->key = v->domains[d].key;
    copy(r->data, v->domains[d].name, VNET_NAME_BYTES);
    for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++)
        if (v->config.nics[i].enabled && v->config.nics[i].domain == d) r->arg0++;
    for (uint32_t i = 0; i < AOS_VNET_MAX_ROUTES; i++)
        if (v->config.routes[i].enabled && v->config.routes[i].domain == d) r->arg1++;
}
static void nic_info(const aos_vnet_t *v, uint32_t i, vnet_control_reply_t *r)
{
    const aos_vnet_nic_t *n = &v->config.nics[i];
    r->key = i;
    r->parent = n->enabled ? v->domains[n->domain].key : 0;
    r->arg0 = n->address; r->arg1 = n->gateway;
    r->arg2 = (v->up[i] ? VNET_NIC_UP : 0) |
              (v->start_connected[i] ? VNET_NIC_START_CONNECTED : 0) |
              (v->managed[i] ? VNET_NIC_MANAGED : 0) |
              (v->attached[i] ? VNET_NIC_BOUND : 0);
    copy(r->data, n->mac, 6); copy(r->data + 6, n->router_mac, 6);
}
static void route_info(const aos_vnet_t *v, uint32_t i, vnet_control_reply_t *r)
{
    const aos_vnet_route_t *t = &v->config.routes[i];
    r->key = v->route_keys[i]; r->parent = v->domains[t->domain].key;
    r->arg0 = t->prefix; r->arg1 = t->prefix_length; r->arg2 = t->nic;
}
/* Discard queue-owned traffic at connection/state changes. Bytes already
 * copied into the guest's own virtqueue cannot be recalled. */
static int purge(aos_vnet_t *v, uint32_t i)
{
    if (!v->attached[i]) return 0;
    aos_net_virt_client_t *q = &v->queues[i];
    if (aos_net_queue_length(q->tx_active) > q->capacity ||
        aos_net_queue_length(q->rx_active) > q->capacity) return -1;
    for (uint32_t k = 0; k < q->capacity; k++) {
        aos_net_buff_desc_t b;
        if (aos_net_queue_dequeue(q->tx_active, q->capacity, &b)) break;
        if (!aos_net_buffer_valid(b.io_or_offset, b.len)) continue;
        b.len = 0; (void)aos_net_queue_enqueue(q->tx_free, q->capacity, b);
    }
    for (uint32_t k = 0; k < q->capacity; k++) {
        aos_net_buff_desc_t b;
        if (aos_net_queue_dequeue(q->rx_active, q->capacity, &b)) break;
        if (!aos_net_buffer_valid(b.io_or_offset, b.len)) continue;
        b.len = 0; (void)aos_net_queue_enqueue(q->rx_free, q->capacity, b);
    }
    return 0;
}
void aos_vnet_control(aos_vnet_t *v, uint64_t badge,
                      const vnet_control_req_t *q, vnet_control_reply_t *r)
{
    if (!r) return;
    *r = (vnet_control_reply_t){ .version = VNET_CONTROL_VERSION };
    if (badge != VNET_CONTROL_BADGE) { r->status = VNET_DENIED; return; }
    if (!v || !q) { r->status = VNET_INVALID; return; }
    r->revision = v->revision;
    if (q->version != VNET_CONTROL_VERSION) { r->status = VNET_BAD_VERSION; return; }
    r->key = q->key;
    if (q->revision && q->revision != v->revision) { r->status = VNET_CONFLICT; return; }
    uint32_t op = q->operation, slot = 0;
    int d = domain_slot(v, q->key), t = route_slot(v, q->key);
    if (op == VNET_GET || op == VNET_LIST) {
        if (op == VNET_LIST) {
            d = -1;
            for (slot = q->key; slot < AOS_VNET_MAX_DOMAINS; slot++)
                if (v->domains[slot].key) { d = (int)slot; break; }
        }
        if (d < 0) { r->status = VNET_NOT_FOUND; cursor(r, VNET_CURSOR_END); return; }
        domain_info(v, (uint32_t)d, r);
        cursor(r, (uint32_t)d + 1u < AOS_VNET_MAX_DOMAINS ? (uint32_t)d + 1u : VNET_CURSOR_END);
        return;
    }
    if (op == VNET_NIC_GET || op == VNET_NIC_LIST) {
        if (q->key >= AOS_NET_QUEUE_CLIENTS) { r->status = VNET_NOT_FOUND; cursor(r, VNET_CURSOR_END); return; }
        nic_info(v, q->key, r);
        cursor(r, q->key + 1u < AOS_NET_QUEUE_CLIENTS ? q->key + 1u : VNET_CURSOR_END);
        return;
    }
    if (op == VNET_ROUTE_GET || op == VNET_ROUTE_LIST) {
        int parent = domain_slot(v, q->parent);
        if (op == VNET_ROUTE_LIST) {
            t = -1;
            if (q->parent && parent < 0) { r->status = VNET_NOT_FOUND; return; }
            for (slot = q->key; slot < AOS_VNET_MAX_ROUTES; slot++)
                if (v->route_keys[slot] && (!q->parent || v->config.routes[slot].domain == (uint32_t)parent)) {
                    t = (int)slot; break;
                }
        }
        if (t < 0) { r->status = VNET_NOT_FOUND; cursor(r, VNET_CURSOR_END); return; }
        route_info(v, (uint32_t)t, r);
        cursor(r, (uint32_t)t + 1u < AOS_VNET_MAX_ROUTES ? (uint32_t)t + 1u : VNET_CURSOR_END);
        return;
    }
    if (!(op == VNET_CREATE || op == VNET_UPDATE || op == VNET_DELETE ||
          (op >= VNET_NIC_ATTACH && op <= VNET_NIC_SET_DOWN) ||
          op == VNET_ROUTE_CREATE || op == VNET_ROUTE_UPDATE || op == VNET_ROUTE_DELETE)) {
        r->status = VNET_INVALID; return;
    }
    if (q->revision != v->revision) { r->status = VNET_CONFLICT; return; }
    if (v->revision == UINT32_MAX ||
        ((op == VNET_CREATE || op == VNET_ROUTE_CREATE) &&
         (!v->next_key || v->next_key == UINT32_MAX))) {
        r->status = VNET_CAPACITY; return;
    }
    aos_vnet_t next = *v;
    int flush = -1;
    if (op == VNET_CREATE || op == VNET_UPDATE) {
        if (op == VNET_UPDATE && d < 0) { r->status = VNET_NOT_FOUND; return; }
        if (!name_valid(q->data)) { r->status = VNET_INVALID; return; }
        for (slot = 0; slot < AOS_VNET_MAX_DOMAINS; slot++)
            if (v->domains[slot].key && (int)slot != (op == VNET_UPDATE ? d : -1) &&
                equal(v->domains[slot].name, q->data, VNET_NAME_BYTES)) { r->status = VNET_EXISTS; return; }
        if (op == VNET_CREATE) {
            for (slot = 0; slot < AOS_VNET_MAX_DOMAINS && v->domains[slot].key; slot++) {}
            if (slot == AOS_VNET_MAX_DOMAINS) { r->status = VNET_CAPACITY; return; }
            d = (int)slot; next.domains[d].key = next.next_key++;
        }
        if (d < 0) { r->status = VNET_NOT_FOUND; return; }
        copy(next.domains[d].name, q->data, VNET_NAME_BYTES);
        r->key = next.domains[d].key;
    } else if (op == VNET_DELETE) {
        if (d < 0) { r->status = VNET_NOT_FOUND; return; }
        for (slot = 0; slot < AOS_NET_QUEUE_CLIENTS; slot++)
            if (v->config.nics[slot].enabled && v->config.nics[slot].domain == (uint32_t)d) { r->status = VNET_BUSY; return; }
        for (slot = 0; slot < AOS_VNET_MAX_ROUTES; slot++)
            if (v->config.routes[slot].enabled && v->config.routes[slot].domain == (uint32_t)d) { r->status = VNET_BUSY; return; }
        next.domains[d].key = 0;
    } else if (op >= VNET_NIC_ATTACH && op <= VNET_NIC_SET_DOWN) {
        slot = q->key;
        if (slot >= AOS_NET_QUEUE_CLIENTS) { r->status = VNET_NOT_FOUND; return; }
        aos_vnet_nic_t *n = &next.config.nics[slot];
        if (op == VNET_NIC_ATTACH) {
            d = domain_slot(v, q->parent);
            if (d < 0) { r->status = VNET_NOT_FOUND; return; }
            if (n->enabled) { r->status = VNET_BUSY; return; }
            if (q->arg2 & ~(VNET_NIC_UP | VNET_NIC_START_CONNECTED)) { r->status = VNET_INVALID; return; }
            *n = (aos_vnet_nic_t){ .enabled = 1, .domain = (uint32_t)d,
                .address = q->arg0, .gateway = q->arg1 };
            copy(n->mac, q->data, 6); copy(n->router_mac, q->data + 6, 6);
            next.managed[slot] = 1;
            next.up[slot] = !!(q->arg2 & VNET_NIC_UP);
            next.start_connected[slot] = !!(q->arg2 & VNET_NIC_START_CONNECTED);
            flush = (int)slot;
        } else {
            if (!n->enabled) { r->status = VNET_NOT_FOUND; return; }
            if (op == VNET_NIC_DETACH) {
                for (uint32_t i = 0; i < AOS_VNET_MAX_ROUTES; i++)
                    if (v->config.routes[i].enabled && v->config.routes[i].nic == slot) { r->status = VNET_BUSY; return; }
                n->enabled = 0; next.up[slot] = next.start_connected[slot] = 0;
                flush = (int)slot;
            } else if (op == VNET_NIC_SET_START) {
                if (q->arg0 > 1) { r->status = VNET_INVALID; return; }
                next.start_connected[slot] = (uint8_t)q->arg0;
            } else {
                next.up[slot] = op == VNET_NIC_SET_UP;
                flush = (int)slot;
            }
        }
        r->key = slot;
    } else {
        if (op == VNET_ROUTE_CREATE) {
            for (slot = 0; slot < AOS_VNET_MAX_ROUTES && v->route_keys[slot]; slot++) {}
            if (slot == AOS_VNET_MAX_ROUTES) { r->status = VNET_CAPACITY; return; }
            t = (int)slot;
            next.route_keys[t] = next.next_key++;
        }
        if (t < 0) { r->status = VNET_NOT_FOUND; return; }
        if (op == VNET_ROUTE_DELETE) {
            next.config.routes[t] = (aos_vnet_route_t){0}; next.route_keys[t] = 0;
        } else {
            d = domain_slot(v, q->parent);
            if (d < 0) { r->status = VNET_NOT_FOUND; return; }
            next.config.routes[t] = (aos_vnet_route_t){1, (uint32_t)d, q->arg0, q->arg1, q->arg2};
            for (slot = 0; slot < AOS_VNET_MAX_ROUTES; slot++) {
                const aos_vnet_route_t *a = &next.config.routes[slot];
                if ((int)slot != t && a->enabled && a->domain == (uint32_t)d &&
                    a->prefix == q->arg0 && a->prefix_length == q->arg1) { r->status = VNET_EXISTS; return; }
            }
        }
        r->key = op == VNET_ROUTE_DELETE ? q->key : next.route_keys[t];
    }
    if (config_valid(&next.config)) { r->status = VNET_INVALID; return; }
    if (flush >= 0 && purge(v, (uint32_t)flush)) { r->status = VNET_BUSY; return; }
    next.revision++;
    *v = next;
    r->revision = v->revision;
}
