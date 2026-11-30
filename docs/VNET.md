# VNET routing domains

VNET is an IPv4 routing engine inside the existing `net_virt` PD. A VNET
scopes a set of virtual NICs and a route table. Each NIC belongs to exactly
one domain; longest-prefix lookup considers only that domain's routes.
Different domains can reuse guest addresses. There is no implicit route
between domains or to the physical NIC. VNET owns no device frame or IRQ.

The private policy and queue contract is `platform/include/platform/vnet.h`.
Version 1 has eight domain identifiers, 32 routes, and up to
`AOS_NET_QUEUE_CLIENTS` NICs (currently three queue clients, two for guests).
Each existing guest still has one emulated virtio-net NIC. Adding more
emulated NICs to a single guest requires additional VMM/device and queue-page
provisioning; this change does not provision those resources.

## Configure

Policy is immutable trusted C configuration compiled into `net_virt`.
A header defines `static const aos_vnet_config_t aos_vnet_boot_config`.
Use the supplied pair policy, or copy it and assign NIC membership,
addresses, MACs and routes before building:

```sh
make build TARGET_ARCH=aarch64 GUEST_OS=both VNET_CONFIG="$PWD/configs/vnet/routed-pair.h"
```

An enabled NIC uses its existing client ID and isolated queue page. Its
`address` is the guest's static IPv4, `gateway` is the router address on that
leg, `mac` is the guest's assigned unicast MAC, and `router_mac` is the
router's unicast MAC on that leg. Addresses and route prefixes are integers
in network significance: `0x0a140002` is `10.20.0.2`. Prefixes must be
canonical; duplicate routes and cross-domain next hops are rejected.
A route selects the statically assigned guest NIC as its next hop.

The pair example puts the primary NIC at `10.20.0.2` with gateway
`10.20.0.1`, and the secondary at `10.30.0.2` with gateway `10.30.0.1`,
in domain 0. Configure those static addresses inside the guests and add
routes to the other guest through the respective gateway. DHCP is not
provided. Gateway ARP works; the router does not answer ICMP echo requests
addressed to itself. Existing host-forwarded SSH and DHCP configuration is
not suitable for these isolated NICs; configure them through guest console.

Without `VNET_CONFIG`, the default empty policy preserves existing network
behavior. A disabled NIC remains on the existing host-NIC/fallback path.
An enabled NIC is excluded from both paths, even when the host NIC exists.
Invalid policy rejects all attachments with `NET_VIRT_ERR_UNAVAILABLE`.
Policy selection participates in the incremental build stamp. Changes to
the policy header rebuild `net_virt`.

## Data path and limits

Guests use the existing VMM-emulated libvmm virtio-net device, isolated sDDF
queues and kick/RX notifications. Attach authorization remains bound to the
root-provisioned client badge. Attach reports `NET_VIRT_HW_VNET` and the
configured MAC, which the VMM advertises through virtio-net. Guests cannot
change membership or routes. No additional control endpoint is introduced.

The engine snapshots each TX frame into private memory before validation.
It validates Ethernet source/destination, the assigned IPv4 source, header
length, total length, checksum and TTL; it forwards IPv4 without options,
including ordinary fragments. It rewrites Ethernet addresses, decrements
TTL and recomputes the IPv4 header checksum. Transport payloads/checksums
are unchanged. It answers only valid ARP requests for the ingress gateway;
broadcasts are not flooded. Misses, TTL expiry, unsupported protocols,
options, spoofed sources and full RX queues cause bounded drops. There is
no dynamic neighbour learning, ICMP error generation, NAT, IPv6, or external
uplink in version 1. A pass drains at most one queue capacity per NIC.

## Verification

`make test-vnet-host` asserts exact forwarded bytes, bidirectional routes,
ARP responses, domain isolation with overlapping addresses, longest-prefix
selection, rejection paths, congestion, corrupt descriptors, cursor wrap
and recovery. It is also part of `make test-host`.

These are host logic tests, not evidence of guest-to-guest routing on seL4.
`make gate` remains required for OS claims; its existing guest network proof
exercises the default policy, not the routed pair. A routed-pair acceptance
run must configure both real guests via console and assert bidirectional
traffic, TTL/checksum changes and isolation from a different VNET. No such
on-target VNET acceptance result is claimed here.
MAC follow-up `task_d5af8f38c9cb4ef8a794e84ec41525d3` retains that acceptance
work with fleet dispatch paused.
