#ifndef AOS_PLATFORM_VNET_H
#define AOS_PLATFORM_VNET_H
#include "contracts/vnet_control.h"
#include <platform/net_virt_pump.h>
#define AOS_VNET_VERSION 2u
#define AOS_VNET_NEIGHBORS 32u
#define AOS_VNET_PENDING 4u
typedef struct {
  uint32_t version, count;
  vnet_object_t objects[VNET_MAX_OBJECTS];
} aos_vnet_config_t;
typedef struct {
  uint32_t rif, ip, port, age;
} aos_vnet_neighbor_t;
typedef struct {
  uint32_t rif, ip, source, age;
  uint16_t len;
  uint8_t data[AOS_NET_BUFFER_SIZE];
} aos_vnet_pending_t;
typedef struct {
  aos_vnet_config_t config, stage;
  uint64_t hits[VNET_MAX_OBJECTS];
  aos_net_virt_client_t queues[AOS_NET_QUEUE_CLIENTS];
  uint8_t attached[AOS_NET_QUEUE_CLIENTS], managed[AOS_NET_QUEUE_CLIENTS],
      up[AOS_NET_QUEUE_CLIENTS];
  uint32_t token[4], owner[4], stage_owner[4];
  uint64_t generation, stage_generation;
  uint32_t revision, stage_revision, expected_count, expected_hash, staging,
      ticks, quarantine_mask;
  aos_vnet_neighbor_t neighbors[AOS_VNET_NEIGHBORS];
  aos_vnet_pending_t pending[AOS_VNET_PENDING];
  uint64_t forwarded, dropped, arp_requests, icmp_errors;
} aos_vnet_t;
const vnet_object_t *aos_vnet_find(const aos_vnet_config_t *, uint32_t id,
                                   uint32_t kind);
const vnet_object_t *aos_vnet_port(const aos_vnet_t *, uint32_t nic);
void aos_vnet_mac(const vnet_object_t *, uint8_t mac[6]);
int aos_vnet_validate(const aos_vnet_config_t *);
uint32_t aos_vnet_hash(const aos_vnet_config_t *);
int aos_vnet_init(aos_vnet_t *, const aos_vnet_config_t *);
int aos_vnet_attach(aos_vnet_t *, uint32_t nic, const aos_net_virt_client_t *);
void aos_vnet_detach(aos_vnet_t *, uint32_t nic);
int aos_vnet_link_up(const aos_vnet_t *, uint32_t nic);
void aos_vnet_control(aos_vnet_t *, uint64_t badge, const vnet_control_req_t *,
                      vnet_control_reply_t *);
uint32_t aos_vnet_pump(aos_vnet_t *);
#endif
