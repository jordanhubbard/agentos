# VNET routing and management

A VNET is an isolated IPv4 routing domain inside `net_virt`. It owns virtual
NIC memberships and static routes. Longest-prefix lookup is confined to one
VNET; different VNETs can reuse IP addresses. There is no implicit external
uplink or cross-domain routing. No additional device/IRQ owner is introduced.

## Object and connection semantics

The management model follows these vSphere concepts, adapted to a routing
engine rather than a vSwitch implementation:

| Concept | agentOS semantics |
|---------|-------------------|
| Managed network object | VNET create, get, list, rename, delete; unique name and boot-lifetime key |
| Configuration version | Every mutation requires the exact observed revision; stale edits return CONFLICT |
| NIC backing | Attach an existing root-provisioned NIC to one VNET; detach removes membership |
| Current connection | NIC up/down controls forwarding and virtio-net carrier |
| Start connection policy | Separate `start_connected` flag applied at the next VMM queue attachment |
| Routing configuration | Route create/get/list/replace/delete, scoped to a VNET and attached egress NIC |
| Dependency protection | Delete VNET only after its NICs/routes are removed; detach NIC only after routes through it are removed |

Reference contracts: [vSphere network management](https://developer.broadcom.com/xapis/vsphere-web-services-api/latest/vim.host.NetworkSystem.html)
and [device connection state](https://developer.broadcom.com/xapis/vsphere-web-services-api/latest/vim.vm.device.VirtualDevice.ConnectInfo.html).
This is not a vSphere wire-compatible API. Start policy is applied by backend
attachment; it does not add VM power-cycle reconciliation or migration.

Keys are never reused within a boot. A deleted key cannot address a newly
created object in the same slot. Keys and revisions are not durable identities
across host reboot; clients must reconnect and rediscover inventory after a
restart. Revisions are global, monotonically increasing, and never wrap.
There are eight VNET slots, 32 routes, and `AOS_NET_QUEUE_CLIENTS` NICs
(currently three queue clients, two for guests). Names contain 1..23 ASCII
letters, digits, dots, underscores or hyphens. Each guest currently has one
emulated NIC; management does not create extra guest hardware or queue pages.

Mutations validate a candidate configuration before publishing it. Errors
leave configuration/revision unchanged. Route updates preserve the route key.
Deletion has no implicit cascade. `up` and `down` preserve membership and routes;
setting start policy does not change current administrative state. Runtime
operational connectivity additionally requires the VMM's queue attachment.

A NIC first claimed by VNET management stays managed until host restart.
Detaching it leaves it disconnected; it never falls back to the physical
NIC or legacy hub. Down/up, attach and detach discard currently queued TX/RX
traffic for that NIC. Already delivered guest virtqueue bytes cannot be
recalled. A corrupt active ring rejects the transition with BUSY. Down or
detached NICs continue to have bounded TX draining/dropping so clients cannot
block other NICs. Route misses or a down preferred next hop drop the packet;
there is no implicit fallback to a less-specific route.

The guest sees `VIRTIO_NET_F_STATUS`, link status and configuration-change
interrupts through the existing libvmm emulated device. A single aligned
carrier word occupies reserved padding in the isolated client queue page
(`platform/net_link.h`). Lost endpoint wakeups are recovered on subsequent
VMM service. Forwarding authority remains private in `net_virt`.

## Runtime API and CLI

`include/contracts/vnet_control.h` defines packed 64-byte request/reply
messages and explicit status codes. Control uses `NET_VIRT_OP_CONTROL` on the
existing endpoint. Root mints a dedicated management badge only for CC-PD;
guest and native queue badges cannot administer or query the inventory.
CC relays `MSG_CC_VNET_CONTROL` through its existing privileged host socket.
It adds no per-user authentication to that socket. The live relay is currently
provisioned on AArch64; the reduced x86 board reports relay unavailable.

Build the CLI with `make -C tools/agentctl`. Commands print structured JSON.
Mutations take an explicit revision from the most recent query/response;
use each mutation's returned revision for the next command. For example, on
an empty image (substitute the keys/revisions returned by your image):

```sh
agentctl --socket /path/to/cc.sock vnet list
agentctl --socket /path/to/cc.sock vnet create 1 production
agentctl --socket /path/to/cc.sock vnet nic attach 2 0 1 10.20.0.2 10.20.0.1 02:00:00:00:00:01 02:00:00:ff:00:01 1 1
agentctl --socket /path/to/cc.sock vnet route create 3 1 10.20.0.2/32 0
```

All commands (REV is mandatory for mutations):

```text
vnet list
vnet get KEY
vnet create REV NAME
vnet update REV KEY NAME
vnet delete REV KEY
vnet nic list
vnet nic get NIC
vnet nic attach REV NIC VNET IP GATEWAY MAC ROUTER_MAC UP START
vnet nic detach REV NIC
vnet nic up REV NIC
vnet nic down REV NIC
vnet nic start REV NIC 0|1
vnet route list [VNET]
vnet route get KEY
vnet route create REV VNET PREFIX/LENGTH NIC
vnet route update REV KEY VNET PREFIX/LENGTH NIC
vnet route delete REV KEY
```

Lists are bounded and return a consistent revision or CONFLICT if changed
while paging. The wire API returns one object per cursor call, with the next
cursor at reply data bytes 28..31; END or NOT_FOUND terminates enumeration.
Queries may supply zero revision for the latest state, or an observed revision
for a consistent snapshot. No unversioned writes are accepted. Error codes
include INVALID, NOT_FOUND, EXISTS, BUSY, CONFLICT, CAPACITY, DENIED,
BAD_VERSION and BAD_SIZE. Re-read inventory after a transport failure before
retrying a mutation: an operation may have committed before its reply was lost.

NIC MAC changes require guest device reconstruction. Attaching an already
running NIC to a VNET must use the MAC that its emulated device advertises.
Guest IP configuration is separate; set the static address and route through
its leg's gateway using the guest console. DHCP is not provided.

## Boot policy and forwarding

`VNET_CONFIG=/absolute/path/policy.h` selects trusted initial C configuration;
that header defines `aos_vnet_boot_config`. The default is empty and preserves
legacy networking for NICs never claimed by management. Existing boot policies
are imported as named `boot-N` objects with generated runtime keys, active NICs
and routes. Discover those keys with `vnet list`.

```sh
make build TARGET_ARCH=aarch64 GUEST_OS=both VNET_CONFIG="$PWD/configs/vnet/routed-pair.h"
```

The pair example assigns `10.20.0.2`/gateway `10.20.0.1` and
`10.30.0.2`/gateway `10.30.0.1` to the two guest NICs in one VNET. It has
no external uplink; existing host-forwarded SSH/DHCP setup does not apply.
Policy changes rebuild the virtualizer. Invalid boot policy rejects all
attachments and control requests instead of selecting legacy networking.
Runtime changes live only in RAM; durable configuration/export/import is
not implemented. Restart restores the selected boot policy.

Each NIC is a point-to-point leg with a statically assigned neighbour.
A route's next hop is the guest assigned to its egress NIC. IP addresses are
network-significance integers on the API (`10.20.0.2` = `0x0a140002`);
prefixes must be canonical and duplicate destination prefixes within a VNET
are rejected. v1 does not offer metrics, ECMP or source-based policy rules.

The engine snapshots untrusted TX bytes before validation. It checks source
IP/MAC, router destination MAC, IPv4 lengths/checksum and TTL. Forwarding
rewrites Ethernet addresses, decrements TTL and recomputes the IP checksum.
Transport bytes are unchanged. ARP answers only requests for the ingress
leg's gateway. There is no broadcast flooding, neighbour learning, IPv4
options, ICMP error/echo service, NAT, IPv6 or external uplink. Each pass is
bounded by private queue capacity.

## Verification

`make test-vnet-host` covers exact packet output, gateway ARP, overlapping
address isolation, longest-prefix selection, invalid packets/descriptors,
congestion, wrap/recovery, CRUD, authorization, stale keys/revisions,
dependency failures, fail-closed detach, queue flushes and down/up recovery.
It is included in `make test-host`.

`make test-vnet-control` runs the real CC/root-badged seL4 control path with
a Buildroot guest. It asserts CRUD replies, revision conflicts, dependency
errors, NIC connection states, stale-key rejection and VMM carrier down/up
configuration IRQ delivery. It does not prove the guest application's view
of carrier changes or routing between two real guests. `make gate` is the
regression gate for both architectures and guest net/block/console I/O.

Real guest-to-guest VNET traffic and overlapping-domain isolation acceptance
remain tracked as `task_d5af8f38c9cb4ef8a794e84ec41525d3`. Management work is
`task_b52f6461f2e24997a86e62cf5f0fe5ef`; fleet dispatch remains paused.
