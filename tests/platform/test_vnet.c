#include "configs/vnet/routed-pair.h"
#include <assert.h>
#include <platform/vnet.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static aos_vnet_t v;
static aos_vnet_config_t cfg;
static aos_net_virt_client_t q[AOS_NET_QUEUE_CLIENTS];
static uint8_t *region, frame[AOS_NET_BUFFER_SIZE];
static void w16(uint8_t *p, unsigned x) {
  p[0] = x >> 8;
  p[1] = x;
}
static void w32(uint8_t *p, uint32_t x) {
  w16(p, x >> 16);
  w16(p + 2, x);
}
static unsigned u16(const uint8_t *p) { return (unsigned)p[0] << 8 | p[1]; }
static uint32_t u32(const uint8_t *p) {
  return (uint32_t)u16(p) << 16 | u16(p + 2);
}
static unsigned sum(const uint8_t *p, unsigned n) {
  unsigned s = 0;
  while (n >= 2) {
    s += u16(p);
    p += 2;
    n -= 2;
  }
  if (n)
    s += (unsigned)*p << 8;
  while (s >> 16)
    s = (s & 65535) + (s >> 16);
  return s;
}
static void fix(void) {
  w16(frame + 24, 0);
  w16(frame + 24, ~sum(frame + 14, 20));
}
static void bind(void) {
  for (unsigned i = 0; i < AOS_NET_QUEUE_CLIENTS; i++) {
    aos_net_client_bind(region, i, &q[i]);
    aos_net_client_init_buffers(&q[i]);
    assert(!aos_vnet_attach(&v, i, &q[i]));
  }
}
static void reset(void) {
  cfg = aos_vnet_boot_config;
  assert(!aos_vnet_init(&v, &cfg));
  bind();
  memset(frame, 0, sizeof(frame));
}
static void packet(unsigned nic, uint32_t src, uint32_t dst, unsigned total) {
  memset(frame, 0, sizeof(frame));
  const vnet_object_t *p = aos_vnet_port(&v, nic),
                      *r = aos_vnet_find(&v.config, p->parent, VNET_RIF);
  aos_vnet_mac(p, frame + 6);
  aos_vnet_mac(r, frame);
  w16(frame + 12, 0x800);
  frame[14] = 0x45;
  w16(frame + 16, total);
  frame[22] = 64;
  frame[23] = 17;
  w32(frame + 26, src);
  w32(frame + 30, dst);
  for (unsigned i = 34; i < 14 + total; i++)
    frame[i] = (uint8_t)(i * 7);
  fix();
}
static void send(unsigned nic, unsigned n) {
  aos_net_buff_desc_t b;
  assert(!aos_net_queue_dequeue(q[nic].tx_free, q[nic].capacity, &b));
  memcpy(q[nic].tx_data + b.io_or_offset, frame, n);
  b.len = n;
  assert(!aos_net_queue_enqueue(q[nic].tx_active, q[nic].capacity, b));
}
static const uint8_t *recv(unsigned nic, unsigned *len) {
  aos_net_buff_desc_t b;
  assert(!aos_net_queue_dequeue(q[nic].rx_active, q[nic].capacity, &b));
  *len = b.len;
  return q[nic].rx_data + b.io_or_offset;
}
static void expect_empty(void) {
  for (unsigned i = 0; i < AOS_NET_QUEUE_CLIENTS; i++)
    assert(!aos_net_queue_length(q[i].rx_active));
}
static void test_forward(void) {
  reset();
  unsigned len;
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 60);
  assert(aos_vnet_pump(&v) == 1);
  const uint8_t *p = recv(1, &len);
  assert(len == 50 && p[22] == 63 && sum(p + 14, 20) == 65535);
  assert(memcmp(p, frame + 6, 6) != 0);
  uint8_t mac[6];
  aos_vnet_mac(aos_vnet_port(&v, 1), mac);
  assert(!memcmp(p, mac, 6));
  assert(!memcmp(p + 26, frame + 26, 24));
  assert(aos_net_queue_length(q[0].tx_free) == AOS_NET_CAPACITY);
  packet(1, 0x0a1e0002, 0x0a140002, 36);
  send(1, 50);
  assert(aos_vnet_pump(&v) == 1);
  p = recv(0, &len);
  assert(p[22] == 63);
  /* Next-hop address and allowed downstream source are independent of NIC IP.
   */
  reset();
  cfg.objects[cfg.count++] = (vnet_object_t){
      .id = 12, .kind = VNET_SOURCE, .parent = 9, .a = 0xc0a83200, .b = 24};
  cfg.objects[cfg.count++] = (vnet_object_t){.id = 13,
                                             .kind = VNET_ROUTE,
                                             .parent = 1,
                                             .a = 0xc0a83200,
                                             .b = 24,
                                             .c = 8,
                                             .d = 0x0a1e0002,
                                             .e = 10};
  assert(!aos_vnet_init(&v, &cfg));
  bind();
  packet(0, 0x0a140002, 0xc0a83209, 36);
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1);
  p = recv(1, &len);
  assert(u32(p + 30) == 0xc0a83209);
  aos_vnet_mac(aos_vnet_port(&v, 1), mac);
  assert(!memcmp(p, mac, 6));
  packet(1, 0xc0a83209, 0x0a140002, 36);
  send(1, 50);
  assert(aos_vnet_pump(&v) == 1);
  p = recv(0, &len);
  assert(u32(p + 26) == 0xc0a83209);
  packet(1, 0xc0a83309, 0x0a140002, 36);
  send(1, 50);
  assert(!aos_vnet_pump(&v));
  expect_empty();
}
static void arp_reply(unsigned nic, uint32_t ip) {
  memset(frame, 0, sizeof(frame));
  const vnet_object_t *p = aos_vnet_port(&v, nic),
                      *r = aos_vnet_find(&v.config, p->parent, VNET_RIF);
  aos_vnet_mac(r, frame);
  aos_vnet_mac(p, frame + 6);
  w16(frame + 12, 0x806);
  w16(frame + 14, 1);
  w16(frame + 16, 0x800);
  frame[18] = 6;
  frame[19] = 4;
  w16(frame + 20, 2);
  aos_vnet_mac(p, frame + 22);
  w32(frame + 28, ip);
  aos_vnet_mac(r, frame + 32);
  w32(frame + 38, r->a);
}
static void test_arp(void) {
  reset();
  cfg.count--;
  assert(!aos_vnet_init(&v, &cfg));
  bind();
  unsigned len;
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1);
  const uint8_t *p = recv(1, &len);
  assert(len == 42 && u16(p + 12) == 0x806 && u16(p + 20) == 1 &&
         u32(p + 38) == 0x0a1e0002 && u32(p + 28) == 0x0a1e0001);
  arp_reply(1, 0x0a1e0002);
  send(1, 42);
  assert(aos_vnet_pump(&v) == 1);
  p = recv(1, &len);
  assert(len == 50 && u16(p + 12) == 0x800 && p[22] == 63);
  expect_empty();
  arp_reply(0, 0x0a140002);
  memset(frame, 255, 6);
  memset(frame + 32, 0, 6);
  w16(frame + 20, 1);
  send(0, 42);
  assert(aos_vnet_pump(&v) == 1);
  p = recv(0, &len);
  assert(u16(p + 20) == 2 && u32(p + 28) == 0x0a140001 &&
         u32(p + 38) == 0x0a140002);
}
static void test_errors(void) {
  reset();
  unsigned len;
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  frame[22] = 1;
  fix();
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1);
  const uint8_t *p = recv(0, &len);
  assert(p[34] == 11 && p[35] == 0 && sum(p + 14, 20) == 65535 &&
         sum(p + 34, len - 34) == 65535);
  packet(0, 0x0a140002, 0x0a280002, 36);
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1);
  p = recv(0, &len);
  assert(p[34] == 3 && p[35] == 0);
  cfg.objects[7].b = 96;
  assert(!aos_vnet_init(&v, &cfg));
  bind();
  packet(0, 0x0a140002, 0x0a1e0002, 180);
  w16(frame + 20, 0x4000);
  fix();
  send(0, 194);
  assert(aos_vnet_pump(&v) == 1);
  p = recv(0, &len);
  assert(p[34] == 3 && p[35] == 4 && u16(p + 40) == 96);
  packet(0, 0x0a140002, 0x0a1e0002, 180);
  send(0, 194);
  assert(aos_vnet_pump(&v) == 3);
  unsigned offset = 0;
  for (unsigned i = 0; i < 3; i++) {
    p = recv(1, &len);
    unsigned n = len - 34;
    assert(u16(p + 16) == len - 14 && sum(p + 14, 20) == 65535 && p[22] == 63);
    assert((u16(p + 20) & 8191) * 8 == offset);
    assert(!memcmp(p + 34, frame + 34 + offset, n));
    assert(!!(u16(p + 20) & 0x2000) == (i < 2));
    offset += n;
  }
  assert(offset == 160);
  packet(0, 0x0a140002, 0x0a140001, 28);
  frame[23] = 1;
  frame[34] = 8;
  frame[35] = 0;
  w16(frame + 36, 0);
  w16(frame + 36, ~sum(frame + 34, 8));
  fix();
  send(0, 42);
  assert(aos_vnet_pump(&v) == 1);
  p = recv(0, &len);
  assert(p[34] == 0 && u32(p + 26) == 0x0a140001 &&
         sum(p + 34, len - 34) == 65535);
}
static vnet_control_reply_t call(uint32_t op, vnet_object_t object,
                                 unsigned status) {
  vnet_control_req_t req = {.version = 2, .operation = op, .object = object};
  vnet_control_reply_t reply;
  for (unsigned i = 0; i < 4; i++)
    req.token[i] = i + 1;
  aos_vnet_control(&v, VNET_CONTROL_BADGE, &req, &reply);
  if (reply.status != status)
    fprintf(stderr, "op %u status %u expected %u\n", op, reply.status, status);
  assert(reply.status == status);
  return reply;
}
static void apply(const aos_vnet_config_t *c, uint64_t generation,
                  unsigned expected) {
  vnet_object_t begin = {.id = v.revision,
                         .kind = c->count,
                         .parent = (uint32_t)generation,
                         .a = generation >> 32,
                         .b = aos_vnet_hash(c),
                         .c = 5};
  call(VNET_BEGIN, begin, VNET_OK);
  for (unsigned i = 0; i < c->count; i++)
    call(VNET_PUT, c->objects[i], VNET_OK);
  call(VNET_COMMIT, (vnet_object_t){0}, expected);
}
static void test_services(void) {
  reset();
  call(VNET_HELLO, (vnet_object_t){0}, VNET_OK);
  cfg.objects[cfg.count++] = (vnet_object_t){.id = 12,
                                             .kind = VNET_RESERVATION,
                                             .parent = 4,
                                             .a = 0x0a140002,
                                             .b = 600};
  cfg.objects[cfg.count++] = (vnet_object_t){.id = 13,
                                             .kind = VNET_DNS,
                                             .parent = 3,
                                             .a = 0x0a140015,
                                             .b = 0x65646f6e};
  apply(&cfg, 1, VNET_OK);
  cfg.objects[11].a++;
  assert(aos_vnet_validate(&cfg) == VNET_INVALID);
  cfg.objects[11].a--;
  cfg.objects[12].b = 0x2e;
  assert(aos_vnet_validate(&cfg) == VNET_INVALID);
  unsigned len;
  packet(0, 0, UINT32_MAX, 328);
  memset(frame, 255, 6);
  memset(frame + 34, 0, 308);
  w16(frame + 34, 68);
  w16(frame + 36, 67);
  w16(frame + 38, 308);
  uint8_t *b = frame + 42;
  w32(b, 0x01010600);
  w32(b + 4, 0x12345678);
  memcpy(b + 28, frame + 6, 6);
  w32(b + 236, 0x63825363);
  w32(b + 240, 0x350101ff);
  send(0, 342);
  assert(aos_vnet_pump(&v) == 1);
  const uint8_t *reply = recv(0, &len);
  assert(len == 342 && u32(reply + 46) == 0x12345678 && reply[284] == 2 &&
         u32(reply + 58) == 0x0a140002 && v.hits[11] == 1);
  b[28] ^= 1;
  send(0, 342);
  assert(!aos_vnet_pump(&v));
  b[28] ^= 1;
  b[241] = 255;
  send(0, 342);
  assert(!aos_vnet_pump(&v));
  packet(0, 0x0a140002, 0x0a140001, 55);
  memset(frame + 34, 0, 35);
  w16(frame + 34, 12345);
  w16(frame + 36, 53);
  w16(frame + 38, 35);
  w16(b + 4, 1);
  memcpy(b + 12, "\4node\4test\0\0\1\0\1", 15);
  send(0, 69);
  assert(aos_vnet_pump(&v) == 1);
  reply = recv(0, &len);
  assert(len == 85 && u32(reply + 81) == 0x0a140015 && v.hits[12] == 1);
  b[12] = 0xc0;
  send(0, 69);
  assert(!aos_vnet_pump(&v));
  b[12] = 4;
  w16(frame + 40, 1);
  send(0, 69);
  assert(!aos_vnet_pump(&v));
  expect_empty();
}
static void test_acl(void) {
  reset();
  call(VNET_HELLO, (vnet_object_t){0}, VNET_OK);
  cfg.objects[cfg.count++] = (vnet_object_t){
      .id = 12, .kind = VNET_ACL, .parent = 4, .a = VNET_INGRESS};
  cfg.objects[cfg.count++] =
      (vnet_object_t){.id = 13, .kind = VNET_RULE, .parent = 12, .e = 20};
  cfg.objects[cfg.count++] = (vnet_object_t){
      .id = 14, .kind = VNET_RULE, .parent = 12, .e = 10, .f = 17, .g = 1};
  apply(&cfg, 1, VNET_OK);
  packet(0, 0x0a140003, 0x0a1e0002, 36);
  send(0, 50);
  assert(!aos_vnet_pump(&v) && !v.hits[13]);
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  w16(frame + 20, 1);
  fix();
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1 && v.hits[13] == 1 && !v.hits[12]);
  vnet_object_t query = {.id = 14, .kind = v.revision};
  assert(call(VNET_HITS, query, VNET_OK).object.a == 1);
  cfg.objects[13].e = 20;
  apply(&cfg, 2, VNET_EXISTS);
  assert(v.revision == query.kind && v.hits[13] == 1);
  cfg.objects[13].e = 10;
  cfg.objects[cfg.count++] = (vnet_object_t){
      .id = 15, .kind = VNET_ACL, .parent = 8, .a = VNET_EGRESS};
  apply(&cfg, 2, VNET_OK);
  call(VNET_HITS, query, VNET_CONFLICT);
  assert(!v.hits[13]);
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  assert(!aos_vnet_pump(&v) && v.hits[13] == 1 && v.hits[14] == 1);
  cfg.objects[14].parent = 2;
  assert(aos_vnet_validate(&cfg) == VNET_INVALID);
}
static void test_control(void) {
  reset();
  call(VNET_HELLO, (vnet_object_t){0}, VNET_OK);
  apply(&cfg, 7, VNET_OK);
  unsigned rev = v.revision;
  apply(&cfg, 7, VNET_OK);
  assert(v.revision == rev);
  cfg.objects[0].a = 0x77656e;
  apply(&cfg, 7, VNET_CONFLICT);
  assert(v.revision == rev);
  apply(&cfg, 8, VNET_OK);
  assert(v.revision == rev + 1);
  vnet_control_reply_t state = call(VNET_STATUS, (vnet_object_t){0}, VNET_OK);
  assert(state.object.parent == 8 && state.object.g == (3u << 8 | 7u));
  v.quarantine_mask = 3;
  state = call(VNET_STATUS, (vnet_object_t){0}, VNET_OK);
  assert(state.object.g == (3u << 16 | 3u << 8 | 7u));
  call(VNET_BEGIN, (vnet_object_t){.id = 1}, VNET_CONFLICT);
  call(VNET_BEGIN,
       (vnet_object_t){.id = v.revision, .kind = 0, .parent = 9, .c = 99},
       VNET_DENIED);
  cfg.objects[7].parent = 999;
  apply(&cfg, 9, VNET_INVALID);
  assert(v.generation == 8);
  vnet_control_req_t req = {
      .version = 2, .operation = VNET_COMMIT, .token = {1, 2, 3, 4}};
  vnet_control_reply_t r;
  aos_vnet_control(&v, UINT64_C(0xa0510001), &req, &r);
  assert(r.status == VNET_DENIED);
  req.token[0] = 99;
  aos_vnet_control(&v, VNET_CONTROL_BADGE, &req, &r);
  assert(r.status == VNET_CONFLICT);
  call(VNET_HELLO, (vnet_object_t){0}, VNET_OK);
  call(VNET_COMMIT, (vnet_object_t){0}, VNET_NOT_FOUND);
  /* Atomic reconfiguration clears router-owned TX and stays fail-closed. */
  cfg = aos_vnet_boot_config;
  cfg.count = 6;
  apply(&cfg, 10, VNET_OK);
  assert(v.managed[1] && !aos_vnet_link_up(&v, 1));
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1);
  unsigned len;
  (void)recv(0, &len);
  expect_empty();
  /* Overlapping IP space is legal only in a different routing domain. */
  cfg = aos_vnet_boot_config;
  cfg.objects[6].parent = 12;
  cfg.objects[6].a = 0x0a140000;
  cfg.objects[7].a = 0x0a140001;
  cfg.objects[9].a = cfg.objects[10].a = 0x0a140002;
  cfg.objects[cfg.count++] =
      (vnet_object_t){.id = 12, .kind = VNET_VRF, .a = 0x6568746f};
  assert(!aos_vnet_validate(&cfg));
  apply(&cfg, 11, VNET_OK);
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  aos_vnet_pump(&v);
  assert(!aos_net_queue_length(q[1].rx_active));
}
static void test_connections(void) {
  reset();
  cfg.objects[3].b = VNET_PORT_UP;
  assert(!aos_vnet_init(&v, &cfg));
  bind();
  assert(!aos_vnet_link_up(&v, 0));
  call(VNET_HELLO, (vnet_object_t){0}, VNET_OK);
  cfg.objects[3].b |= VNET_PORT_START;
  apply(&cfg, 1, VNET_OK);
  assert(!aos_vnet_link_up(&v, 0));
  cfg.objects[3].e++;
  apply(&cfg, 2, VNET_OK);
  assert(aos_vnet_link_up(&v, 0));
  cfg.objects[3].b &= ~VNET_PORT_START;
  apply(&cfg, 3, VNET_OK);
  assert(aos_vnet_link_up(&v, 0));
}
static void test_bounds(void) {
  reset();
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  w16(frame + 20, 0x1fff);
  fix();
  send(0, 50);
  assert(!aos_vnet_pump(&v));
  expect_empty();
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  frame[6] ^= 2;
  send(0, 50);
  assert(!aos_vnet_pump(&v));
  expect_empty();
  packet(0, 0x0a140003, 0x0a1e0002, 36);
  send(0, 50);
  assert(!aos_vnet_pump(&v));
  expect_empty();
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  frame[24] ^= 1;
  send(0, 50);
  assert(!aos_vnet_pump(&v));
  aos_net_buff_desc_t bad = {.io_or_offset = UINT64_MAX, .len = 50};
  assert(!aos_net_queue_enqueue(q[0].tx_active, q[0].capacity, bad));
  assert(!aos_vnet_pump(&v));
  bad.io_or_offset = 1;
  assert(!aos_net_queue_enqueue(q[0].tx_active, q[0].capacity, bad));
  assert(!aos_vnet_pump(&v));
  q[0].tx_active->head = q[0].tx_active->tail = UINT16_MAX;
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1);
  reset();
  q[0].tx_active->tail = AOS_NET_CAPACITY + 1;
  assert(!aos_vnet_pump(&v));
  assert(!q[0].tx_active->head);
  reset();
  q[1].rx_free->buffers[0].io_or_offset = UINT64_MAX;
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  assert(!aos_vnet_pump(&v));
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1);
  cfg.objects[8].a = 99;
  assert(aos_vnet_validate(&cfg));
  cfg = aos_vnet_boot_config;
  cfg.objects[7].parent = 999;
  assert(aos_vnet_validate(&cfg));
  cfg = aos_vnet_boot_config;
  cfg.objects[cfg.count++] = (vnet_object_t){.id = 12,
                                             .kind = VNET_ROUTE,
                                             .parent = 1,
                                             .a = 0,
                                             .b = 0,
                                             .c = 8,
                                             .d = 0x0a140002};
  assert(aos_vnet_validate(&cfg));
  cfg = aos_vnet_boot_config;
  cfg.objects[6].b = 33;
  assert(aos_vnet_validate(&cfg));
}
static void test_reconfigure_preserves_rx_ownership(void) {
  reset();
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 60);
  assert(aos_vnet_pump(&v) == 1);
  uint16_t rx_head = q[1].rx_active->head, free_tail = q[1].rx_free->tail;
  aos_net_buff_desc_t published =
      q[1].rx_active->buffers[rx_head % q[1].capacity];
  call(VNET_HELLO, (vnet_object_t){0}, VNET_OK);
  cfg.objects[8].b &= ~VNET_PORT_UP;
  apply(&cfg, 1, VNET_OK);
  /* Only the VMM may advance RX-active head or RX-free tail. A topology
   * edit must not become a competing consumer/producer of these rings. */
  assert(q[1].rx_active->head == rx_head && q[1].rx_free->tail == free_tail);
  aos_net_buff_desc_t received;
  assert(!aos_net_queue_dequeue(q[1].rx_active, q[1].capacity, &received));
  assert(received.io_or_offset == published.io_or_offset &&
         received.len == published.len);
  assert(q[1].rx_data[received.io_or_offset + 22] == 63);
  received.len = 0;
  assert(!aos_net_queue_enqueue(q[1].rx_free, q[1].capacity, received));
  assert(aos_net_queue_length(q[1].rx_free) == AOS_NET_CAPACITY);
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 60);
  assert(!aos_vnet_pump(&v));
  assert(!aos_net_queue_length(q[1].rx_active));
}
static void test_attach_restarts_neighbor_resolution(void) {
  reset();
  assert(cfg.objects[cfg.count - 1].kind == VNET_NEIGHBOR);
  cfg.count--; /* Resolve the second guest through ARP rather than statically.
                */
  assert(!aos_vnet_init(&v, &cfg));
  bind();
  aos_vnet_detach(&v, 1);
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 60);
  assert(!aos_vnet_pump(&v));
  assert(v.pending[0].len); /* Probe could not reach the detached transport. */
  aos_net_client_init_buffers(&q[1]);
  assert(!aos_vnet_attach(&v, 1, &q[1]));
  assert(!v.pending[0].len);
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 60);
  assert(aos_vnet_pump(&v) == 1);
  unsigned len;
  const uint8_t *arp = recv(1, &len);
  assert(len == 42 && u16(arp + 12) == 0x806 && u32(arp + 38) == 0x0a1e0002);
}
static void test_detach_rebind(void) {
  reset();
  aos_vnet_config_t topology = v.config;
  uint32_t revision = v.revision;
  v.neighbors[0] = (aos_vnet_neighbor_t){.rif = 8, .ip = 0x0a1e0002};
  v.pending[0] = (aos_vnet_pending_t){.rif = 8, .len = 60};
  aos_vnet_detach(&v, 1);
  assert(!v.attached[1] && !v.queues[1].rx_active);
  assert(!aos_vnet_link_up(&v, 1));
  assert(!v.neighbors[0].rif && !v.pending[0].len);
  assert(!memcmp(&v.config, &topology, sizeof(topology)) &&
         v.revision == revision);
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 60);
  (void)aos_vnet_pump(&v);
  assert(!aos_net_queue_length(q[1].rx_active));
  aos_net_client_init_buffers(&q[1]);
  assert(!aos_vnet_attach(&v, 1, &q[1]));
  assert(aos_vnet_link_up(&v, 1));
  assert(!memcmp(&v.config, &topology, sizeof(topology)));
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 60);
  assert(aos_vnet_pump(&v) == 1);
  unsigned len;
  assert(recv(1, &len)[22] == 63);
}
static void test_attach_restarts_unresolved_neighbor(void) {
  reset();
  cfg.count--; /* Learn the secondary neighbor dynamically. */
  assert(!aos_vnet_init(&v, &cfg));
  bind();
  aos_vnet_detach(&v, 1);
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  assert(!aos_vnet_pump(&v));
  assert(v.pending[0].len); /* No attached peer could receive the ARP probe. */
  aos_net_client_init_buffers(&q[1]);
  assert(!aos_vnet_attach(&v, 1, &q[1]));
  assert(!v.pending[0].len);
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1);
  unsigned len;
  const uint8_t *probe = recv(1, &len);
  assert(len == 42 && u16(probe + 12) == 0x806 &&
         u32(probe + 38) == 0x0a1e0002);
  arp_reply(1, 0x0a1e0002);
  send(1, 42);
  assert(aos_vnet_pump(&v) == 1);
  assert(recv(1, &len)[22] == 63);
}
static void test_queue_recreation(void) {
  reset();
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  aos_vnet_detach(&v, 0);
  aos_vnet_detach(&v, 1);
  /* Retired mappings may be revoked immediately after detach. */
  assert(!v.attached[0] && !v.attached[1]);
  assert(!v.queues[0].tx_active && !v.queues[1].rx_active);
  assert(!aos_vnet_pump(&v));
  assert(!aos_vnet_link_up(&v, 0));
  aos_net_client_init_buffers(&q[0]);
  aos_net_client_init_buffers(&q[1]);
  assert(!aos_vnet_attach(&v, 0, &q[0]));
  assert(!aos_vnet_attach(&v, 1, &q[1]));
  assert(aos_vnet_link_up(&v, 0));
  packet(0, 0x0a140002, 0x0a1e0002, 36);
  send(0, 50);
  assert(aos_vnet_pump(&v) == 1);
}
int main(void) {
  region = calloc(AOS_NET_QUEUE_CLIENTS, AOS_NET_CLIENT_STRIDE);
  assert(region);
  test_forward();
  test_arp();
  test_errors();
  test_control();
  test_acl();
  test_services();
  test_connections();
  test_bounds();
  test_reconfigure_preserves_rx_ownership();
  test_attach_restarts_neighbor_resolution();
  test_detach_rebind();
  test_queue_recreation();
  test_attach_restarts_unresolved_neighbor();
  free(region);
  puts("PASS: VNET v2 graph, next hops, downstream prefixes, ARP, ICMP/MTU, "
       "atomic control, RX ownership and isolation");
}
