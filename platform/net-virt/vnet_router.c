/* Bounded IPv4 router over private snapshots of isolated sDDF client queues. */
#include <platform/vnet.h>
static void cp(void *d, const void *s, uint32_t n) {
  uint8_t *a = d;
  const uint8_t *b = s;
  while (n--)
    *a++ = *b++;
}
static int eq(const void *a, const void *b, uint32_t n) {
  const uint8_t *x = a, *y = b;
  while (n--)
    if (*x++ != *y++)
      return 0;
  return 1;
}
static uint16_t u16(const uint8_t *p) {
  return (uint16_t)((uint16_t)p[0] << 8 | p[1]);
}
static uint32_t u32(const uint8_t *p) {
  return (uint32_t)u16(p) << 16 | u16(p + 2);
}
static void w16(uint8_t *p, uint32_t a) {
  p[0] = (uint8_t)(a >> 8);
  p[1] = (uint8_t)a;
}
static void w32(uint8_t *p, uint32_t a) {
  w16(p, a >> 16);
  w16(p + 2, a);
}
static uint32_t mask(uint32_t n) { return n ? UINT32_MAX << (32 - n) : 0; }
static uint16_t checksum(const uint8_t *p, uint32_t n) {
  uint32_t s = 0;
  while (n >= 2) {
    s += u16(p);
    p += 2;
    n -= 2;
  }
  if (n)
    s += (uint32_t)*p << 8;
  while (s >> 16)
    s = (s & 65535) + (s >> 16);
  return (uint16_t)~s;
}
static const vnet_object_t *find(const aos_vnet_t *v, uint32_t id,
                                 uint32_t kind) {
  return aos_vnet_find(&v->config, id, kind);
}
static const vnet_object_t *subnet(const aos_vnet_t *v,
                                   const vnet_object_t *r) {
  return r ? find(v, r->parent, VNET_SUBNET) : 0;
}
static int unicast(uint32_t ip) {
  return ip >> 24 && ip >> 24 != 127 && ip >> 24 < 224;
}
static int allowed(const aos_vnet_t *v, const vnet_object_t *p, uint32_t ip) {
  if (!unicast(ip))
    return 0;
  const vnet_object_t *local = subnet(v, find(v, p->parent, VNET_RIF));
  if (local && local->b < 31 && (ip & mask(local->b)) == local->a &&
      (ip == local->a || ip == (local->a | ~mask(local->b))))
    return 0;
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *s = &v->config.objects[i];
    if (s->kind == VNET_SOURCE && s->parent == p->id &&
        (ip & mask(s->b)) == s->a)
      return 1;
  }
  return 0;
}
/* At most three applicable lists per direction. No per-flow state. */
static int acl_allowed(aos_vnet_t *v, const vnet_object_t *p, const uint8_t *ip,
                       uint32_t direction) {
  const vnet_object_t *s = subnet(v, find(v, p->parent, VNET_RIF));
  if (!s)
    return 0;
  const vnet_object_t *objects = v->config.objects;
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *acl = &objects[i];
    if (acl->kind != VNET_ACL || acl->a != direction ||
        (acl->parent != p->id && acl->parent != p->parent &&
         acl->parent != s->parent))
      continue;
    uint32_t best = i;
    for (uint32_t j = 0; j < v->config.count; j++) {
      const vnet_object_t *r = &objects[j];
      if (r->kind == VNET_RULE && r->parent == acl->id &&
          (best == i || r->e < objects[best].e) && (!r->f || r->f == ip[9]) &&
          (u32(ip + 12) & mask(r->b)) == r->a &&
          (u32(ip + 16) & mask(r->d)) == r->c)
        best = j;
    }
    if (v->hits[best] != UINT64_MAX)
      v->hits[best]++;
    if (!(best == i ? acl->b : objects[best].g))
      return 0;
  }
  return 1;
}
static int deliver(aos_vnet_t *v, const vnet_object_t *p, const uint8_t *frame,
                   uint16_t len) {
  if (!p || !v->attached[p->a] || !v->up[p->a] || !len ||
      len > AOS_NET_BUFFER_SIZE)
    return 0;
  if (len >= 34 && u16(frame + 12) == 0x0800 &&
      !acl_allowed(v, p, frame + 14, VNET_EGRESS))
    return 0;
  aos_net_virt_client_t *q = &v->queues[p->a];
  aos_net_buff_desc_t b;
  if (aos_net_queue_length(q->rx_active) >= q->capacity ||
      aos_net_queue_dequeue(q->rx_free, q->capacity, &b))
    return 0;
  if (!aos_net_buffer_valid(b.io_or_offset, len))
    return 0;
  cp(q->rx_data + b.io_or_offset, frame, len);
  b.len = len;
  if (!aos_net_queue_enqueue(q->rx_active, q->capacity, b))
    return 1;
  b.len = 0;
  (void)aos_net_queue_enqueue(q->rx_free, q->capacity, b);
  return 0;
}
static const vnet_object_t *neighbor(aos_vnet_t *v, uint32_t rif, uint32_t ip) {
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *n = &v->config.objects[i];
    if (n->kind == VNET_NEIGHBOR && n->parent == rif && n->a == ip)
      return find(v, n->b, VNET_PORT);
  }
  for (uint32_t i = 0; i < AOS_VNET_NEIGHBORS; i++) {
    aos_vnet_neighbor_t *n = &v->neighbors[i];
    if (n->rif == rif && n->ip == ip && v->ticks - n->age < 2048)
      return find(v, n->port, VNET_PORT);
  }
  return 0;
}
static int learn(aos_vnet_t *v, const vnet_object_t *p, uint32_t ip) {
  const vnet_object_t *r = find(v, p->parent, VNET_RIF), *s = subnet(v, r);
  if (!s || !allowed(v, p, ip) || (ip & mask(s->b)) != s->a || ip == r->a ||
      (s->b < 31 && (ip == s->a || ip == (s->a | ~mask(s->b)))))
    return 0;
  const vnet_object_t *old = neighbor(v, r->id, ip);
  if (old && old->id != p->id)
    return 0;
  uint32_t slot = 0, age = 0;
  for (uint32_t i = 0; i < AOS_VNET_NEIGHBORS; i++) {
    aos_vnet_neighbor_t *n = &v->neighbors[i];
    if ((n->rif == r->id && n->ip == ip) || !n->rif) {
      slot = i;
      break;
    }
    if (v->ticks - n->age >= age) {
      age = v->ticks - n->age;
      slot = i;
    }
  }
  v->neighbors[slot] = (aos_vnet_neighbor_t){r->id, ip, p->id, v->ticks};
  return 1;
}
static uint32_t arp_probe(aos_vnet_t *v, const vnet_object_t *r, uint32_t ip) {
  uint8_t f[42] = {0}, mac[6];
  aos_vnet_mac(r, mac);
  for (uint32_t i = 0; i < 6; i++)
    f[i] = 255;
  cp(f + 6, mac, 6);
  w16(f + 12, 0x806);
  w16(f + 14, 1);
  w16(f + 16, 0x800);
  f[18] = 6;
  f[19] = 4;
  w16(f + 20, 1);
  cp(f + 22, mac, 6);
  w32(f + 28, r->a);
  w32(f + 38, ip);
  uint32_t n = 0;
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *p = &v->config.objects[i];
    if (p->kind == VNET_PORT && p->parent == r->id)
      n += (uint32_t)deliver(v, p, f, 42);
  }
  v->arp_requests++;
  return n;
}
static uint32_t arp(aos_vnet_t *v, const vnet_object_t *p, uint8_t *f,
                    uint16_t len) {
  const vnet_object_t *r = find(v, p->parent, VNET_RIF);
  uint8_t mac[6], pm[6], broadcast[6] = {255, 255, 255, 255, 255, 255};
  aos_vnet_mac(r, mac);
  aos_vnet_mac(p, pm);
  if (len < 42 || u16(f + 14) != 1 || u16(f + 16) != 0x800 || f[18] != 6 ||
      f[19] != 4 || !eq(f + 22, pm, 6) || u32(f + 38) != r->a)
    return 0;
  uint32_t op = u16(f + 20);
  if (op == 1) {
    if (!eq(f, broadcast, 6) && !eq(f, mac, 6))
      return 0;
  } else if (op == 2) {
    if (!eq(f, mac, 6) || !eq(f + 32, mac, 6))
      return 0;
  } else
    return 0;
  if (!learn(v, p, u32(f + 28)))
    return 0;
  if (op == 2)
    return 0;
  cp(f, pm, 6);
  cp(f + 6, mac, 6);
  cp(f + 32, f + 22, 10);
  cp(f + 22, mac, 6);
  w32(f + 28, r->a);
  w16(f + 20, 2);
  return (uint32_t)deliver(v, p, f, 42);
}
static uint32_t icmp(aos_vnet_t *v, const vnet_object_t *p, const uint8_t *f,
                     uint32_t type, uint32_t code, uint32_t mtu,
                     uint32_t source) {
  const uint8_t *ip = f + 14;
  uint16_t total = u16(ip + 2), frag = u16(ip + 6);
  if ((frag & 0x1fff) || !unicast(u32(ip + 12)) || !unicast(u32(ip + 16)))
    return 0;
  if (type != 0 && ip[9] == 1 && total > 20 &&
      (ip[20] == 3 || ip[20] == 4 || ip[20] == 5 || ip[20] == 11 ||
       ip[20] == 12))
    return 0;
  uint8_t out[AOS_NET_BUFFER_SIZE] = {0}, mac[6];
  aos_vnet_mac(p, mac);
  cp(out, mac, 6);
  const vnet_object_t *r = find(v, p->parent, VNET_RIF);
  aos_vnet_mac(r, mac);
  cp(out + 6, mac, 6);
  w16(out + 12, 0x800);
  uint32_t payload;
  if (type == 0) {
    payload = total - 20;
    cp(out + 34, ip + 20, payload);
  } else {
    uint32_t quote = total < 28 ? total : 28;
    payload = 8 + quote;
    cp(out + 42, ip, quote);
    w16(out + 40, mtu);
  }
  out[14] = 0x45;
  w16(out + 16, 20 + payload);
  out[22] = 64;
  out[23] = 1;
  w32(out + 26, source ? source : r->a);
  w32(out + 30, u32(ip + 12));
  w16(out + 24, checksum(out + 14, 20));
  out[34] = (uint8_t)type;
  out[35] = (uint8_t)code;
  w16(out + 36, 0);
  w16(out + 36, checksum(out + 34, payload));
  uint32_t n = (uint32_t)deliver(v, p, out, (uint16_t)(34 + payload));
  if (type && n)
    v->icmp_errors++;
  return n;
}
static int udp_valid(const uint8_t *ip, uint32_t total) {
  if (total < 28 || ip[9] != 17 || (u16(ip + 6) & 0xbfff) ||
      u16(ip + 24) != total - 20 || !u16(ip + 20))
    return 0;
  if (!u16(ip + 26))
    return 1;
  uint32_t sum = (uint16_t)~checksum(ip + 12, 8) + 17u + total - 20;
  sum += (uint16_t)~checksum(ip + 20, total - 20);
  while (sum >> 16)
    sum = (sum & 65535) + (sum >> 16);
  return sum == 65535;
}
static int reply_udp(aos_vnet_t *v, const vnet_object_t *p,
                     const vnet_object_t *r, uint8_t *out, uint32_t dst,
                     uint16_t src_port, uint16_t dst_port, uint32_t n,
                     uint32_t index) {
  aos_vnet_mac(p, out);
  if (dst == UINT32_MAX)
    for (uint32_t k = 0; k < 6; k++)
      out[k] = 0xff;
  aos_vnet_mac(r, out + 6);
  w16(out + 12, 0x800);
  uint8_t *ip = out + 14;
  ip[0] = 0x45;
  ip[8] = 64;
  ip[9] = 17;
  w16(ip + 2, n + 28);
  w32(ip + 12, r->a);
  w32(ip + 16, dst);
  w16(ip + 10, checksum(ip, 20));
  w16(ip + 20, src_port);
  w16(ip + 22, dst_port);
  w16(ip + 24, n + 8);
  uint32_t sum = (uint16_t)~checksum(ip + 12, 8) + 17u + n + 8;
  sum += (uint16_t)~checksum(ip + 20, n + 8);
  while (sum >> 16)
    sum = (sum & 65535) + (sum >> 16);
  w16(ip + 26, sum == 65535 ? 65535 : ~sum);
  int sent = deliver(v, p, out, (uint16_t)(n + 42));
  if (sent && v->hits[index] != UINT64_MAX)
    v->hits[index]++;
  return sent;
}
/* Only DISCOVER/REQUEST from the assigned port. No relay, option overload,
 * dynamic allocation, or broadcast replication across client queues. */
static int dhcp(aos_vnet_t *v, const vnet_object_t *p, const vnet_object_t *r,
                const uint8_t *f, uint16_t len) {
  const uint8_t *ip = f + 14, *b = ip + 28;
  uint32_t total = u16(ip + 2), src = u32(ip + 12);
  if (ip[0] != 0x45 || total < 269 || total > len - 14u || !ip[8] ||
      checksum(ip, 20) || !udp_valid(ip, total) || u16(ip + 20) != 68 ||
      u16(ip + 22) != 67 || u32(b) != 0x01010600 || u32(b + 12) != src ||
      u32(b + 24) || !eq(b + 28, f + 6, 6) || u32(b + 236) != 0x63825363)
    return 0;
  uint32_t type = 0, requested = 0, server = 0, end = 0;
  for (uint32_t i = 240; i < total - 28;) {
    uint32_t code = b[i++];
    if (code == 255) {
      end = 1;
      break;
    }
    if (!code)
      continue;
    if (i >= total - 28)
      return 0;
    uint32_t n = b[i++];
    if (n > total - 28 - i || code == 52)
      return 0;
    if (code == 53) {
      if (type || n != 1 || (b[i] != 1 && b[i] != 3))
        return 0;
      type = b[i];
    } else if (code == 50) {
      if (requested || n != 4 || !(requested = u32(b + i)))
        return 0;
    } else if (code == 54) {
      if (server || n != 4 || !(server = u32(b + i)))
        return 0;
    }
    i += n;
  }
  if (!end || !type || (server && server != r->a) ||
      (type == 1 && (src || server)) ||
      (type == 3 && (src ? (requested || server) : !requested)))
    return 0;
  int dns = 0;
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *o = &v->config.objects[i];
    if (o->kind == VNET_DNS && o->parent == r->id)
      dns = 1;
  }
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *o = &v->config.objects[i];
    if (o->kind != VNET_RESERVATION || o->parent != p->id)
      continue;
    if ((src && (src != o->a || !allowed(v, p, src))) ||
        (type == 3 && requested && requested != o->a) ||
        !acl_allowed(v, p, ip, VNET_INGRESS))
      return 0;
    uint8_t out[342] = {0}, *d = out + 42;
    cp(d, b, 12);
    d[0] = 2;
    w32(d + 16, o->a);
    cp(d + 28, f + 6, 6);
    w32(d + 236, 0x63825363);
    d[240] = 53;
    d[241] = 1;
    d[242] = type == 1 ? 2 : 5;
    d[243] = 54;
    d[244] = 4;
    w32(d + 245, r->a);
    d[249] = 51;
    d[250] = 4;
    w32(d + 251, o->b);
    d[255] = 1;
    d[256] = 4;
    w32(d + 257, mask(subnet(v, r)->b));
    d[261] = 3;
    d[262] = 4;
    w32(d + 263, r->a);
    if (dns) {
      d[267] = 6;
      d[268] = 4;
      w32(d + 269, r->a);
    }
    d[dns ? 273 : 267] = 255;
    return reply_udp(v, p, r, out, (b[10] & 128) ? UINT32_MAX : o->a, 67, 68,
                     300, i);
  }
  return 0;
}
/* One uncompressed question for a local label under .test. Answers are
 * constructed from the ingress RIF's records alone. No upstream fallback. */
static int local_dns(aos_vnet_t *v, const vnet_object_t *p,
                     const vnet_object_t *r, const uint8_t *ip,
                     uint32_t total) {
  if (total < 52 || !udp_valid(ip, total))
    return 0;
  const uint8_t *b = ip + 28;
  uint32_t n = b[12], question = 23 + n;
  if (!n || n > 23 || total < 28 + question || (u16(b + 2) & ~0x0120u) ||
      u16(b + 4) != 1 || u32(b + 6) || b[13 + n] != 4 || b[18 + n] ||
      u16(b + 21 + n) != 1)
    return 0;
  for (uint32_t k = 0; k < 4; k++)
    if ((b[14 + n + k] | 32) != (uint8_t)"test"[k])
      return 0;
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *o = &v->config.objects[i];
    if (o->kind != VNET_DNS || o->parent != r->id)
      continue;
    const uint8_t *label = (const uint8_t *)o + 16;
    uint32_t j = 0;
    for (; j < n; j++) {
      uint8_t ch = b[13 + j];
      if (ch >= 'A' && ch <= 'Z')
        ch += 32;
      if (!ch || ch != label[j])
        break;
    }
    if (j != n || label[n])
      continue;
    uint8_t out[128] = {0}, *d = out + 42;
    cp(d, b, question);
    w16(d + 2, 0x8400 | (u16(b + 2) & 0x100));
    w16(d + 10, 0);
    if (u16(b + 19 + n) == 1) {
      w16(d + 6, 1);
      uint8_t *a = d + question;
      w16(a, 0xc00c);
      w16(a + 2, 1);
      w16(a + 4, 1);
      w16(a + 10, 4);
      w32(a + 12, o->a);
      question += 16;
    }
    return reply_udp(v, p, r, out, u32(ip + 12), 53, u16(ip + 20), question, i);
  }
  return 0;
}
static uint32_t ipv4(aos_vnet_t *v, const vnet_object_t *in, uint8_t *f,
                     uint16_t len, int pending) {
  const vnet_object_t *ir = find(v, in->parent, VNET_RIF), *is = subnet(v, ir);
  uint8_t mac[6];
  aos_vnet_mac(ir, mac);
  if (len < 34)
    return 0;
  uint8_t *ip = f + 14;
  uint32_t total = u16(ip + 2), flags = u16(ip + 6), dst = u32(ip + 16);
  if (!pending && len >= 42 && ip[9] == 17 && u16(ip + 22) == 67 &&
      (dst == UINT32_MAX || dst == ir->a) &&
      (eq(f, mac, 6) || (u32(f) == UINT32_MAX && u16(f + 4) == 65535)))
    return (uint32_t)dhcp(v, in, ir, f, len);
  if (!eq(f, mac, 6))
    return 0;
  if (ip[0] != 0x45 || total < 20 || total > len - 14u || checksum(ip, 20) ||
      !ip[8] || !allowed(v, in, u32(ip + 12)) || !unicast(dst) ||
      (flags & 0x8000) || ((flags & 0x2000) && ((total - 20) % 8)) ||
      (flags & 0x1fff) * 8 + total - 20 > 65515 ||
      ((flags & 0x4000) && (flags & 0x3fff)) ||
      (!pending && !acl_allowed(v, in, ip, VNET_INGRESS))) {
    v->dropped++;
    return 0;
  }
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *r = &v->config.objects[i],
                        *s = r->kind == VNET_RIF ? subnet(v, r) : 0;
    if (s && s->parent == is->parent && r->a == dst) {
      if (r == ir && ip[9] == 17 && total >= 28 && u16(ip + 22) == 53)
        return (uint32_t)local_dns(v, in, r, ip, total);
      if (ip[9] == 1 && !(flags & 0x3fff) && total >= 28 && ip[20] == 8 &&
          !ip[21] && !checksum(ip + 20, total - 20))
        return icmp(v, in, f, 0, 0, 0, dst);
      return icmp(v, in, f, 3, ip[9] == 17 ? 3 : 2, 0, dst);
    }
  }
  if (ip[8] <= 1)
    return icmp(v, in, f, 11, 0, 0, 0);
  const vnet_object_t *rif = 0;
  int best = -1;
  uint32_t metric = UINT32_MAX, next = dst, type = 0;
  /* Connected routes are automatically derived from router interfaces. */
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *r = &v->config.objects[i],
                        *s = r->kind == VNET_RIF ? subnet(v, r) : 0;
    if (s && s->parent == is->parent && (dst & mask(s->b)) == s->a &&
        (int)s->b > best) {
      rif = r;
      best = (int)s->b;
      metric = 0;
    }
  }
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *r = &v->config.objects[i];
    if (r->kind == VNET_ROUTE && r->parent == is->parent &&
        (dst & mask(r->b)) == r->a &&
        ((int)r->b > best || ((int)r->b == best && r->e < metric))) {
      best = (int)r->b;
      metric = r->e;
      rif = find(v, r->c, VNET_RIF);
      next = r->d ? r->d : dst;
      type = r->f;
    }
  }
  if (type == VNET_ROUTE_BLACKHOLE) {
    v->dropped++;
    return 0;
  }
  if (!rif || type == VNET_ROUTE_UNREACHABLE)
    return icmp(v, in, f, 3, 0, 0, 0);
  const vnet_object_t *os = subnet(v, rif);
  if (os->b < 31 && (dst == os->a || dst == (os->a | ~mask(os->b)))) {
    v->dropped++;
    return 0;
  }
  if (total > rif->b && (flags & 0x4000))
    return icmp(v, in, f, 3, 4, rif->b, 0);
  const vnet_object_t *out = neighbor(v, rif->id, next);
  if (!out) {
    if (pending)
      return 0;
    for (uint32_t i = 0; i < AOS_VNET_PENDING; i++)
      if (v->pending[i].len && v->pending[i].rif == rif->id &&
          v->pending[i].ip == next && v->pending[i].source == in->id)
        return 0;
    for (uint32_t i = 0; i < AOS_VNET_PENDING; i++)
      if (!v->pending[i].len) {
        v->pending[i].rif = rif->id;
        v->pending[i].ip = next;
        v->pending[i].source = in->id;
        v->pending[i].age = v->ticks;
        v->pending[i].len = (uint16_t)(14 + total);
        cp(v->pending[i].data, f, 14 + total);
        return arp_probe(v, rif, next);
      }
    v->dropped++;
    return 0;
  }
  if (!v->attached[out->a] || !v->up[out->a]) {
    v->dropped++;
    return 0;
  }
  aos_vnet_mac(out, mac);
  cp(f, mac, 6);
  aos_vnet_mac(rif, mac);
  cp(f + 6, mac, 6);
  ip[8]--;
  uint32_t delivered = 0;
  if (total <= rif->b) {
    w16(ip + 10, 0);
    w16(ip + 10, checksum(ip, 20));
    delivered = (uint32_t)deliver(v, out, f, (uint16_t)(14 + total));
  } else {
    uint8_t fragment[AOS_NET_BUFFER_SIZE];
    uint32_t max = (rif->b - 20) & ~7u;
    for (uint32_t off = 0; off < total - 20; off += max) {
      uint32_t n = total - 20 - off;
      if (n > max)
        n = max;
      cp(fragment, f, 34);
      cp(fragment + 34, ip + 20 + off, n);
      w16(fragment + 16, 20 + n);
      w16(fragment + 20,
          ((flags & 0x1fff) + off / 8) |
              ((off + n < total - 20 || (flags & 0x2000)) ? 0x2000 : 0));
      w16(fragment + 24, 0);
      w16(fragment + 24, checksum(fragment + 14, 20));
      delivered += (uint32_t)deliver(v, out, fragment, (uint16_t)(34 + n));
    }
  }
  if (delivered)
    v->forwarded++;
  else
    v->dropped++;
  return delivered;
}
uint32_t aos_vnet_pump(aos_vnet_t *v) {
  if (!v)
    return 0;
  v->ticks++;
  uint32_t delivered = 0;
  uint8_t packet[AOS_NET_BUFFER_SIZE], mac[6];
  for (uint32_t turn = 0; turn < AOS_NET_QUEUE_CLIENTS; turn++) {
    uint32_t i = (turn + v->ticks) % AOS_NET_QUEUE_CLIENTS;
    if (!v->attached[i] || !v->managed[i])
      continue;
    const vnet_object_t *p = aos_vnet_port(v, i);
    aos_net_virt_client_t *q = &v->queues[i];
    for (uint32_t n = 0; n < q->capacity; n++) {
      aos_net_buff_desc_t b;
      if (aos_net_queue_dequeue(q->tx_active, q->capacity, &b))
        break;
      if (!aos_net_buffer_valid(b.io_or_offset, b.len) || !b.len)
        continue;
      cp(packet, q->tx_data + b.io_or_offset, b.len);
      if (p && v->up[i] && b.len >= 14) {
        aos_vnet_mac(p, mac);
        if (eq(packet + 6, mac, 6)) {
          if (u16(packet + 12) == 0x806)
            delivered += arp(v, p, packet, b.len);
          else if (u16(packet + 12) == 0x800)
            delivered += ipv4(v, p, packet, b.len, 0);
        } else
          v->dropped++;
      } else
        v->dropped++;
      b.len = 0;
      (void)aos_net_queue_enqueue(q->tx_free, q->capacity, b);
    }
  }
  for (uint32_t i = 0; i < AOS_VNET_PENDING; i++)
    if (v->pending[i].len) {
      aos_vnet_pending_t *p = &v->pending[i];
      if (v->ticks - p->age > 64) {
        p->len = 0;
        v->dropped++;
        continue;
      }
      if (neighbor(v, p->rif, p->ip)) {
        const vnet_object_t *in = find(v, p->source, VNET_PORT);
        uint16_t len = p->len;
        cp(packet, p->data, len);
        p->len = 0;
        if (in && v->up[in->a])
          delivered += ipv4(v, in, packet, len, 1);
      }
    }
  return delivered;
}
