/* Private net_virt routing contract. Addresses are host integer values in
 * network significance (10.0.0.1 == 0x0a000001), never native wire casts.
 * Configuration is trusted boot policy, copied only after full validation.
 * A member is a point-to-point guest NIC with a static IPv4/MAC neighbour.
 * No guest-controlled learning, cross-domain routes, or implicit uplink. */
#ifndef AOS_PLATFORM_VNET_H
#define AOS_PLATFORM_VNET_H
#include <platform/net_virt_pump.h>
#define AOS_VNET_VERSION 1u
#define AOS_VNET_MAX_DOMAINS 8u
#define AOS_VNET_MAX_ROUTES 32u

typedef struct {
    uint32_t enabled;
    uint32_t domain;
    uint32_t address;             /* assigned guest source IPv4 */
    uint32_t gateway;             /* router IPv4 on this leg */
    uint8_t mac[6];               /* assigned guest MAC */
    uint8_t router_mac[6];
} aos_vnet_nic_t;
typedef struct {
    uint32_t enabled;
    uint32_t domain;
    uint32_t prefix;
    uint32_t prefix_length;       /* 0..32, longest prefix wins */
    uint32_t nic;                 /* static next hop is this NIC's guest */
} aos_vnet_route_t;
typedef struct {
    uint32_t version;
    aos_vnet_nic_t nics[AOS_NET_QUEUE_CLIENTS];
    aos_vnet_route_t routes[AOS_VNET_MAX_ROUTES];
} aos_vnet_config_t;
typedef struct {
    aos_vnet_config_t config;
    aos_net_virt_client_t queues[AOS_NET_QUEUE_CLIENTS];
    uint8_t attached[AOS_NET_QUEUE_CLIENTS];
} aos_vnet_t;
/* Failure clears state: malformed boot policy must never select legacy I/O. */
int aos_vnet_init(aos_vnet_t *v, const aos_vnet_config_t *config);
int aos_vnet_attach(aos_vnet_t *v, uint32_t nic, const aos_net_virt_client_t *q);
/* Drains at most one private queue capacity per NIC. Returns RX deliveries.
 * Drops malformed/unsupported traffic, TTL expiry, misses and congestion.
 * TX buffers are recycled; invalid descriptors are quarantined. */
uint32_t aos_vnet_pump(aos_vnet_t *v);
#endif
