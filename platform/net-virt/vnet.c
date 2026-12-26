#include <platform/vnet.h>
static uint32_t mask(uint32_t n) { return n ? UINT32_MAX << (32 - n) : 0; }
static int ip(uint32_t a) { return a >> 24 && a >> 24 != 127 && a >> 24 < 224; }
static int prefix(uint32_t a, uint32_t n) {
  return n <= 32 && (a & mask(n)) == a;
}
static int contains(uint32_t p, uint32_t n, uint32_t a) {
  return (a & mask(n)) == p;
}
const vnet_object_t *aos_vnet_find(const aos_vnet_config_t *c, uint32_t id,
                                   uint32_t kind) {
  if (!id || !c || c->count > VNET_MAX_OBJECTS)
    return 0;
  for (uint32_t i = 0; i < c->count; i++)
    if (c->objects[i].id == id && c->objects[i].kind == kind)
      return &c->objects[i];
  return 0;
}
const vnet_object_t *aos_vnet_port(const aos_vnet_t *v, uint32_t nic) {
  for (uint32_t i = 0; i < v->config.count; i++) {
    const vnet_object_t *o = &v->config.objects[i];
    if (o->kind == VNET_PORT && o->a == nic)
      return o;
  }
  return 0;
}
void aos_vnet_mac(const vnet_object_t *o, uint8_t mac[6]) {
  for (uint32_t i = 0; i < 4; i++)
    mac[i] = (uint8_t)(o->c >> (8 * i));
  mac[4] = (uint8_t)o->d;
  mac[5] = (uint8_t)(o->d >> 8);
}
static int valid_mac(const vnet_object_t *o) {
  return !(o->c & 1) && (o->c || o->d) && !(o->d >> 16);
}
static const vnet_object_t *subnet(const aos_vnet_config_t *c,
                                   const vnet_object_t *rif) {
  return rif ? aos_vnet_find(c, rif->parent, VNET_SUBNET) : 0;
}
static int host(const vnet_object_t *s, uint32_t a) {
  return s && prefix(s->a, s->b) && ip(a) && contains(s->a, s->b, a) &&
         (s->b >= 31 || (a != s->a && a != (s->a | ~mask(s->b))));
}
int aos_vnet_validate(const aos_vnet_config_t *c) {
  if (!c || c->version != AOS_VNET_VERSION || c->count > VNET_MAX_OBJECTS)
    return VNET_INVALID;
  for (uint32_t i = 0; i < c->count; i++) {
    const vnet_object_t *o = &c->objects[i], *p = 0, *s = 0;
    if (!o->id || o->id == UINT32_MAX || (i && o->id <= c->objects[i - 1].id))
      return VNET_INVALID;
    switch (o->kind) {
    case VNET_VRF: {
      const uint8_t *n = (const uint8_t *)&o->a;
      uint32_t k = 0;
      if (o->parent || o->g || !n[0])
        return VNET_INVALID;
      for (; k < VNET_NAME_BYTES && n[k]; k++)
        if (!((n[k] >= 'a' && n[k] <= 'z') || (n[k] >= 'A' && n[k] <= 'Z') ||
              (n[k] >= '0' && n[k] <= '9') || n[k] == '_' || n[k] == '-' ||
              n[k] == '.'))
          return VNET_INVALID;
      if (k == VNET_NAME_BYTES)
        return VNET_INVALID;
      for (; k < VNET_NAME_BYTES; k++)
        if (n[k])
          return VNET_INVALID;
      break;
    }
    case VNET_SUBNET:
      if (!aos_vnet_find(c, o->parent, VNET_VRF) || !prefix(o->a, o->b) ||
          o->c || o->d || o->e || o->f || o->g)
        return VNET_INVALID;
      break;
    case VNET_RIF:
      s = aos_vnet_find(c, o->parent, VNET_SUBNET);
      if (!host(s, o->a) || o->b < 68 || o->b > AOS_NET_BUFFER_SIZE - 14 ||
          !valid_mac(o) || o->e || o->f || o->g)
        return VNET_INVALID;
      break;
    case VNET_PORT:
      p = aos_vnet_find(c, o->parent, VNET_RIF);
      if (!p || o->a >= AOS_NET_QUEUE_CLIENTS || (o->b & ~7u) ||
          !valid_mac(o) || o->f || o->g)
        return VNET_INVALID;
      if (o->c == p->c && o->d == p->d)
        return VNET_INVALID;
      break;
    case VNET_SOURCE:
      if (!aos_vnet_find(c, o->parent, VNET_PORT) || !prefix(o->a, o->b) ||
          o->c || o->d || o->e || o->f || o->g)
        return VNET_INVALID;
      break;
    case VNET_NEIGHBOR:
      p = aos_vnet_find(c, o->b, VNET_PORT);
      s = subnet(c, aos_vnet_find(c, o->parent, VNET_RIF));
      if (!p || p->parent != o->parent || !host(s, o->a) || o->c || o->d ||
          o->e || o->f || o->g)
        return VNET_INVALID;
      {
        int allowed = 0;
        for (uint32_t k = 0; k < c->count; k++)
          if (c->objects[k].kind == VNET_SOURCE &&
              c->objects[k].parent == p->id && c->objects[k].b <= 32 &&
              contains(c->objects[k].a, c->objects[k].b, o->a))
            allowed = 1;
        if (!allowed)
          return VNET_INVALID;
      }
      break;
    case VNET_RESERVATION: {
      p = aos_vnet_find(c, o->parent, VNET_PORT);
      const vnet_object_t *r = p ? aos_vnet_find(c, p->parent, VNET_RIF) : 0;
      s = subnet(c, r);
      if (!host(s, o->a) || o->a == r->a || r->b < 576 ||
          (p->b & VNET_PORT_UPLINK) || o->b < 60 || o->b > 86400 || o->c ||
          o->d || o->e || o->f || o->g)
        return VNET_INVALID;
      int authorized = 0;
      for (uint32_t k = 0; k < c->count; k++) {
        const vnet_object_t *src = &c->objects[k];
        if (src->kind != VNET_SOURCE || src->b > 32 ||
            !contains(src->a, src->b, o->a))
          continue;
        const vnet_object_t *other = aos_vnet_find(c, src->parent, VNET_PORT);
        const vnet_object_t *os =
            other ? subnet(c, aos_vnet_find(c, other->parent, VNET_RIF)) : 0;
        if (os && os->parent == s->parent && other != p)
          return VNET_INVALID;
        if (other == p && src->b == 32)
          authorized = 1;
      }
      if (!authorized)
        return VNET_INVALID;
      break;
    }
    case VNET_DNS: {
      p = aos_vnet_find(c, o->parent, VNET_RIF);
      if (!host(subnet(c, p), o->a) || p->b < 576)
        return VNET_INVALID;
      const uint8_t *name = (const uint8_t *)o + 16;
      if (!name[0] || name[23])
        return VNET_INVALID;
      for (uint32_t j = 0; j < 23; j++) {
        uint8_t ch = name[j];
        if ((!ch && name[j + 1]) ||
            (ch && !(ch >= 'a' && ch <= 'z') && !(ch >= '0' && ch <= '9')))
          return VNET_INVALID;
      }
      break;
    }
    case VNET_ACL:
      if ((!aos_vnet_find(c, o->parent, VNET_PORT) &&
           !aos_vnet_find(c, o->parent, VNET_RIF) &&
           !aos_vnet_find(c, o->parent, VNET_VRF)) ||
          (o->a != VNET_INGRESS && o->a != VNET_EGRESS) || o->b > 1 || o->c ||
          o->d || o->e || o->f || o->g)
        return VNET_INVALID;
      break;
    case VNET_RULE:
      if (!aos_vnet_find(c, o->parent, VNET_ACL) || !prefix(o->a, o->b) ||
          !prefix(o->c, o->d) || o->f > 255 || o->g > 1)
        return VNET_INVALID;
      break;
    case VNET_ROUTE:
      if (!aos_vnet_find(c, o->parent, VNET_VRF) || !prefix(o->a, o->b) ||
          o->f > VNET_ROUTE_UNREACHABLE || o->g)
        return VNET_INVALID;
      if (o->f != VNET_ROUTE_FORWARD) {
        if (o->c || o->d)
          return VNET_INVALID;
        break;
      }
      p = aos_vnet_find(c, o->c, VNET_RIF);
      s = subnet(c, p);
      if (!s || s->parent != o->parent ||
          (o->d && (!host(s, o->d) || o->d == p->a)))
        return VNET_INVALID;
      break;
    default:
      return VNET_INVALID;
    }
    for (uint32_t j = 0; j < i; j++) {
      const vnet_object_t *x = &c->objects[j];
      if (o->kind != x->kind)
        continue;
      if (o->kind == VNET_VRF) {
        int same = 1;
        for (uint32_t k = 0; k < VNET_NAME_BYTES; k++)
          if (((const uint8_t *)&o->a)[k] != ((const uint8_t *)&x->a)[k])
            same = 0;
        if (same)
          return VNET_EXISTS;
      }
      if (o->kind == VNET_SUBNET && o->parent == x->parent) {
        uint32_t n = o->b < x->b ? o->b : x->b;
        if (contains(o->a, n, x->a))
          return VNET_INVALID;
      }
      if (o->kind == VNET_RIF && o->parent == x->parent)
        return VNET_EXISTS;
      if (o->kind == VNET_RESERVATION && o->parent == x->parent)
        return VNET_EXISTS;
      if (o->kind == VNET_DNS && o->parent == x->parent && o->b == x->b &&
          o->c == x->c && o->d == x->d && o->e == x->e && o->f == x->f &&
          o->g == x->g)
        return VNET_EXISTS;
      if (o->kind == VNET_PORT && o->a == x->a)
        return VNET_EXISTS;
      if (o->kind == VNET_PORT && o->parent == x->parent && o->c == x->c &&
          o->d == x->d)
        return VNET_EXISTS;
      if (o->parent == x->parent && ((o->kind == VNET_ACL && o->a == x->a) ||
                                     (o->kind == VNET_RULE && o->e == x->e)))
        return VNET_EXISTS;
      if (o->kind == VNET_NEIGHBOR && o->parent == x->parent && o->a == x->a)
        return VNET_EXISTS;
      if (o->kind == VNET_ROUTE && o->parent == x->parent && o->a == x->a &&
          o->b == x->b && o->e == x->e)
        return VNET_EXISTS;
      if (o->kind == VNET_SOURCE) {
        const vnet_object_t *a = aos_vnet_find(c, o->parent, VNET_PORT),
                            *b = aos_vnet_find(c, x->parent, VNET_PORT);
        const vnet_object_t
            *sa = subnet(c, a ? aos_vnet_find(c, a->parent, VNET_RIF) : 0),
            *sb = subnet(c, b ? aos_vnet_find(c, b->parent, VNET_RIF) : 0);
        if (sa && sb && sa->parent == sb->parent) {
          uint32_t n = o->b < x->b ? o->b : x->b;
          if (contains(o->a, n, x->a))
            return VNET_INVALID;
        }
      }
    }
  }
  /* No guest may claim any router's own address in the same domain. */
  for (uint32_t i = 0; i < c->count; i++)
    if (c->objects[i].kind == VNET_SOURCE) {
      const vnet_object_t *o = &c->objects[i],
                          *p = aos_vnet_find(c, o->parent, VNET_PORT);
      const vnet_object_t *s =
          subnet(c, p ? aos_vnet_find(c, p->parent, VNET_RIF) : 0);
      for (uint32_t j = 0; j < c->count; j++)
        if (c->objects[j].kind == VNET_RIF) {
          const vnet_object_t *r = &c->objects[j], *rs = subnet(c, r);
          if (s && rs && s->parent == rs->parent && contains(o->a, o->b, r->a))
            return VNET_INVALID;
        }
    }
  return VNET_OK;
}
uint32_t aos_vnet_hash(const aos_vnet_config_t *c) {
  uint32_t h = 2166136261u;
  for (uint32_t i = 0; i < c->count; i++) {
    const uint32_t *w = (const uint32_t *)&c->objects[i];
    for (uint32_t j = 0; j < 10; j++)
      for (uint32_t b = 0; b < 4; b++) {
        h ^= (uint8_t)(w[j] >> (8 * b));
        h *= 16777619u;
      }
  }
  return h;
}
int aos_vnet_init(aos_vnet_t *v, const aos_vnet_config_t *c) {
  if (!v)
    return -1;
  *v = (aos_vnet_t){0};
  if (aos_vnet_validate(c))
    return -1;
  v->config = *c;
  v->revision = 1;
  for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
    const vnet_object_t *p = aos_vnet_port(v, i);
    if (p) {
      v->managed[i] = 1;
      v->up[i] = !!(p->b & VNET_PORT_UP);
    }
  }
  return 0;
}
static void clear_forwarding_cache(aos_vnet_t *v) {
  for (uint32_t i = 0; i < AOS_VNET_NEIGHBORS; i++)
    v->neighbors[i] = (aos_vnet_neighbor_t){0};
  for (uint32_t i = 0; i < AOS_VNET_PENDING; i++)
    v->pending[i] = (aos_vnet_pending_t){0};
}
int aos_vnet_attach(aos_vnet_t *v, uint32_t nic,
                    const aos_net_virt_client_t *q) {
  aos_net_virt_t check = {0};
  if (!v || nic >= AOS_NET_QUEUE_CLIENTS || v->attached[nic] ||
      aos_net_virt_add_client(&check, q))
    return -1;
  /* Traffic while this queue was absent may have left unresolved probes.
   * They must not suppress ARP or retain packets across a new attachment. */
  clear_forwarding_cache(v);
  v->queues[nic] = *q;
  v->attached[nic] = 1;
  const vnet_object_t *p = aos_vnet_port(v, nic);
  if (p)
    v->up[nic] = !!(p->b & VNET_PORT_START);
  return 0;
}
void aos_vnet_detach(aos_vnet_t *v, uint32_t nic) {
  if (!v || nic >= AOS_NET_QUEUE_CLIENTS)
    return;
  v->attached[nic] = 0;
  v->queues[nic] = (aos_net_virt_client_t){0};
  /* Cached frames and learned neighbours cannot cross queue generations. */
  clear_forwarding_cache(v);
}
int aos_vnet_link_up(const aos_vnet_t *v, uint32_t nic) {
  return nic < AOS_NET_QUEUE_CLIENTS && v->attached[nic] &&
         aos_vnet_port(v, nic) && v->up[nic];
}
static int words_equal(const uint32_t *a, const uint32_t *b, uint32_t n) {
  for (uint32_t i = 0; i < n; i++)
    if (a[i] != b[i])
      return 0;
  return 1;
}
static int purge(aos_vnet_t *v) {
  for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++)
    if (v->attached[i] && (v->managed[i] || aos_vnet_port(v, i))) {
      aos_net_virt_client_t *q = &v->queues[i];
      if (aos_net_queue_length(q->tx_active) > q->capacity ||
          aos_net_queue_length(q->rx_active) > q->capacity)
        return -1;
    }
  for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++)
    if (v->attached[i] && v->managed[i]) {
      aos_net_virt_client_t *q = &v->queues[i];
      for (uint32_t n = 0; n < q->capacity; n++) {
        aos_net_buff_desc_t b;
        if (aos_net_queue_dequeue(q->tx_active, q->capacity, &b))
          break;
        if (aos_net_buffer_valid(b.io_or_offset, b.len)) {
          b.len = 0;
          (void)aos_net_queue_enqueue(q->tx_free, q->capacity, b);
        }
      }
      /* RX-active belongs to the client consumer and RX-free to its
       * producer. Published frames have crossed the forwarding boundary;
       * reclaiming them here races the VMM and duplicates buffer ownership. */
    }
  return 0;
}
static void state(const aos_vnet_t *v, vnet_object_t *o) {
  *o = (vnet_object_t){.id = v->revision,
                       .kind = v->config.count,
                       .parent = (uint32_t)v->generation,
                       .a = (uint32_t)(v->generation >> 32),
                       .b = aos_vnet_hash(&v->config),
                       .c = v->owner[0],
                       .d = v->owner[1],
                       .e = v->owner[2],
                       .f = v->owner[3],
                       .g = v->quarantine_mask << 16};
  for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
    if (v->attached[i])
      o->g |= 1u << i;
    if (v->attached[i] && aos_vnet_link_up(v, i))
      o->g |= 1u << (8 + i);
  }
}
void aos_vnet_control(aos_vnet_t *v, uint64_t badge,
                      const vnet_control_req_t *q, vnet_control_reply_t *r) {
  *r = (vnet_control_reply_t){.version = VNET_CONTROL_VERSION};
  if (badge != VNET_CONTROL_BADGE) {
    r->status = VNET_DENIED;
    return;
  }
  if (!v || !q) {
    r->status = VNET_INVALID;
    return;
  }
  if (q->version != VNET_CONTROL_VERSION) {
    r->status = VNET_BAD_VERSION;
    return;
  }
  uint32_t token[4];
  for (uint32_t i = 0; i < 4; i++)
    token[i] = q->token[i];
  if (q->operation == VNET_HELLO) {
    if (!(token[0] | token[1] | token[2] | token[3])) {
      r->status = VNET_INVALID;
      return;
    }
    for (uint32_t i = 0; i < 4; i++)
      v->token[i] = token[i];
    v->staging = 0;
  } else if (!words_equal(token, v->token, 4) ||
             !(token[0] | token[1] | token[2] | token[3])) {
    r->status = VNET_CONFLICT;
    return;
  }
  for (uint32_t i = 0; i < 4; i++)
    r->token[i] = token[i];
  vnet_object_t o = q->object;
  switch (q->operation) {
  case VNET_HELLO:
  case VNET_STATUS:
    break;
  case VNET_HITS:
    if (o.kind != v->revision) {
      r->status = VNET_CONFLICT;
      break;
    }
    for (uint32_t i = 0; i < v->config.count; i++) {
      const vnet_object_t *x = &v->config.objects[i];
      if (x->id == o.id &&
          (x->kind == VNET_RULE || x->kind == VNET_ACL ||
           x->kind == VNET_RESERVATION || x->kind == VNET_DNS)) {
        r->object = (vnet_object_t){.id = o.id,
                                    .kind = v->revision,
                                    .a = (uint32_t)v->hits[i],
                                    .b = (uint32_t)(v->hits[i] >> 32)};
        return;
      }
    }
    r->status = VNET_NOT_FOUND;
    break;
  case VNET_GET:
    if (o.kind && o.kind != v->revision)
      r->status = VNET_CONFLICT;
    else if (o.id >= v->config.count)
      r->status = VNET_NOT_FOUND;
    else {
      r->object = v->config.objects[o.id];
      return;
    }
    break;
  case VNET_BEGIN: {
    uint32_t owner[4] = {o.c, o.d, o.e, o.f};
    if (o.id != v->revision) {
      r->status = VNET_CONFLICT;
      break;
    }
    if (!(owner[0] | owner[1] | owner[2] | owner[3]) ||
        o.kind > VNET_MAX_OBJECTS) {
      r->status = VNET_INVALID;
      break;
    }
    if ((v->owner[0] | v->owner[1] | v->owner[2] | v->owner[3]) &&
        !words_equal(owner, v->owner, 4)) {
      r->status = VNET_DENIED;
      break;
    }
    v->stage = (aos_vnet_config_t){.version = AOS_VNET_VERSION};
    v->expected_count = o.kind;
    v->expected_hash = o.b;
    v->stage_generation = (uint64_t)o.parent | ((uint64_t)o.a << 32);
    for (uint32_t i = 0; i < 4; i++)
      v->stage_owner[i] = owner[i];
    if (!v->stage_generation || v->stage_generation < v->generation) {
      r->status = VNET_CONFLICT;
      v->staging = 0;
      break;
    }
    v->stage_revision = v->revision;
    v->staging = 1;
    break;
  }
  case VNET_PUT:
    if (!v->staging)
      r->status = VNET_NOT_FOUND;
    else if (v->stage.count >= v->expected_count)
      r->status = VNET_CAPACITY;
    else if (!o.id || (v->stage.count &&
                       o.id <= v->stage.objects[v->stage.count - 1].id))
      r->status = VNET_INVALID;
    else
      v->stage.objects[v->stage.count++] = o;
    break;
  case VNET_ABORT:
    v->staging = 0;
    break;
  case VNET_COMMIT:
    if (!v->staging) {
      r->status = VNET_NOT_FOUND;
      break;
    }
    if (v->stage_revision != v->revision) {
      r->status = VNET_CONFLICT;
      break;
    }
    if (v->stage.count != v->expected_count ||
        aos_vnet_hash(&v->stage) != v->expected_hash) {
      r->status = VNET_INVALID;
      break;
    }
    r->status = (uint32_t)aos_vnet_validate(&v->stage);
    if (r->status)
      break;
    if (v->stage_generation == v->generation) {
      if (v->stage.count != v->config.count ||
          !words_equal((const uint32_t *)v->stage.objects,
                       (const uint32_t *)v->config.objects,
                       v->config.count * 10))
        r->status = VNET_CONFLICT;
      else
        v->staging = 0;
      break;
    }
    if (v->revision == UINT32_MAX) {
      r->status = VNET_CAPACITY;
      break;
    }
    /* Include newly managed ports in the flush/fence before publishing. */
    {
      uint8_t old[AOS_NET_QUEUE_CLIENTS];
      for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
        old[i] = v->managed[i];
        for (uint32_t j = 0; j < v->stage.count; j++)
          if (v->stage.objects[j].kind == VNET_PORT &&
              v->stage.objects[j].a == i)
            v->managed[i] = 1;
      }
      if (purge(v)) {
        for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++)
          v->managed[i] = old[i];
        r->status = VNET_BUSY;
        break;
      }
    }
    uint8_t connection[AOS_NET_QUEUE_CLIENTS];
    for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
      const vnet_object_t *old = aos_vnet_port(v, i), *next = 0;
      for (uint32_t j = 0; j < v->stage.count; j++)
        if (v->stage.objects[j].kind == VNET_PORT && v->stage.objects[j].a == i)
          next = &v->stage.objects[j];
      connection[i] = next ? !!(next->b & VNET_PORT_UP) : 0;
      if (old && next && old->id == next->id && old->e == next->e &&
          !((old->b ^ next->b) & VNET_PORT_UP))
        connection[i] = v->up[i];
    }
    v->config = v->stage;
    for (uint32_t i = 0; i < VNET_MAX_OBJECTS; i++)
      v->hits[i] = 0;
    v->generation = v->stage_generation;
    for (uint32_t i = 0; i < 4; i++)
      v->owner[i] = v->stage_owner[i];
    for (uint32_t i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
      v->up[i] = connection[i];
    }
    for (uint32_t i = 0; i < AOS_VNET_NEIGHBORS; i++)
      v->neighbors[i] = (aos_vnet_neighbor_t){0};
    for (uint32_t i = 0; i < AOS_VNET_PENDING; i++)
      v->pending[i].len = 0;
    v->revision++;
    v->staging = 0;
    break;
  default:
    r->status = VNET_INVALID;
  }
  {
    vnet_object_t info;
    state(v, &info);
    r->object = info;
  }
}
