# VNET IPv4 routing and durable management

VNET v2 separates an IPv4 routing domain (VRF), subnets, router interfaces
(RIFs), guest NIC ports, allowed source prefixes, neighbors and routes.
`net_virt` owns the forwarding state and isolated sDDF queues. It owns no
device frame or IRQ. Guest kernels use the existing libvmm emulated NICs.

In v0.11.0 a durable route describes forwarding intent. It grants no
workload ownership. The migration labs separately fence network and disk
access before resuming a writer. See [the design](../DESIGN.md).

## Object model

| Object | Parent and meaning |
|---|---|
| VRF | Named isolated routing table; addresses may overlap across VRFs |
| Subnet | VRF and canonical IPv4 prefix; overlap inside one VRF is rejected |
| RIF | Subnet, router address/MAC and MTU; supplies a connected route |
| Port | RIF and root-provisioned queue identity/MAC; administrative up and start-connected flags |
| Source | Port and allowed source prefix; multiple downstream prefixes are supported |
| Neighbor | RIF and on-link IPv4 address mapped to a port's MAC |
| Route | VRF, destination prefix, metric, egress RIF and optional on-link next-hop IP; forward, blackhole or unreachable |

A port attaches an existing queue to a RIF. Deleting the port detaches that
NIC from VNET; it does not destroy the guest's emulated NIC or retire its
queue generation. Adding a port attaches it. Updating its parent moves its backing.
Dependent objects must be removed or changed in the same transaction.
The root still provisions two guest queues and one native queue; management
does not create more guest hardware. A port's MAC must match an already
bound guest's advertised MAC. The optional `uplink` role describes a
queue-backed port; it does not provision a physical uplink, NAT or bridging.

IDs are durable unsigned integers scoped to a controller store. Creation
allocates monotonically; deleted IDs cannot be reused. Names are unique,
1..23 ASCII letters, digits, dots, underscores or hyphens. The complete graph
is bounded to 96 records. Each NIC belongs to at most one port. Multiple
ports can share a RIF, with distinct MACs and nonoverlapping source claims.
There is no guest-to-guest Ethernet flooding or shared L2 switch service.

`up` changes current forwarding and virtio carrier. `start_connected` is
applied on the next backend queue attachment; changing it alone does not
change current carrier. Queue binding is distinct from administrative state.
A detached or down managed port drops traffic and never returns to the legacy
hub. Backend queue detach and attach invalidate learned neighbors and pending
packets, including unresolved probes accumulated while a peer was absent.
Topology replacement drains router-owned queued TX and invalidates
learned neighbors and pending packets. Frames already published into client
RX queues have crossed the forwarding boundary and remain client-owned;
they may be delivered after a topology change. The router never consumes a
client's RX-active ring or produces to its RX-free ring. Corrupt active rings
reject replacement with BUSY.

## Addressing and forwarding

IP addresses in the wire contract are network-significance integers
(`10.20.0.2` is `0x0a140002`). Guest address assignment is separate from source
authorization. A `source` record authorizes a prefix; it does not configure an
address in the guest. No guest may claim a router address in its VRF.

Longest-prefix lookup considers connected and static routes in the ingress
VRF. Lower metric wins among equal prefix lengths; connected routes win ties.
Equal static prefix/metric duplicates are rejected. An explicit next hop must
be on the selected RIF's subnet and differ from its router address. Zero
next hop means resolve the destination itself on that RIF. Routes reference
router interfaces, not guest NICs. Failure to resolve or deliver the chosen
route does not select a less-specific route. There is no recursive next-hop
resolution or ECMP.

Static neighbors map on-link IPs to ports. Bounded ARP learning verifies the
port MAC and source authorization on the same RIF. ARP probes go only to
eligible ports on that RIF. The cache holds 32 neighbors and the first-packet
queue holds four packets. Aging uses service-pass counts, not wall-clock
leases; pending packets expire after 64 passes. Exhaustion drops traffic.

The router snapshots guest bytes before validation, verifies Ethernet/IP
source identity, destination MAC, lengths, checksum and TTL, rewrites Ethernet
addresses, decrements TTL and recalculates the IP checksum. Transport bytes
are unchanged. It serves gateway ARP and ICMP echo, TTL exceeded, unreachable,
and DF fragmentation-needed responses. Oversize IPv4 packets with DF clear
are fragmented to the egress MTU. IPv4 options and multicast/broadcast
forwarding are unsupported. Each ingress pass is bounded by queue capacity,
with a rotating starting queue.

## Stateless IPv4 access lists

The durable manifest accepts these records, shown here for port 4.

```text
acl 17 4 in deny
rule 18 17 10.20.0.2/32 10.20.0.1/32 10 1 allow
```

Attach at most one list per VRF, RIF or port in each direction. The list
specifies an explicit default. Absent lists permit traffic subject to all
other checks. A rule names its list, canonical source and destination
prefixes, unique numeric priority (lowest wins), IP protocol (0 means any)
and action. Lists run in ID order and the first denial ends evaluation.
Ingress follows source validation. Egress includes locally generated IPv4
and runs before enqueue. Each fragment uses the same header fields. ARP
retains its own checks. There is no L4 inspection, connection state or NAT.
An already delivered packet cannot be recalled by a graph update.

Use the existing generation-checked create, update, delete or apply operations.
The 96-record graph includes ACLs and rules. Each direction scans the graph
once for lists and at most three times for rules, plus attachment lookup.
Online `hits ID` verifies the applied graph and runtime revision. A saturating
64-bit counter records each winning rule or list default, even if a later
list or full queue prevents delivery. Counters reset on replacement or boot.
They are runtime diagnostics, outside durable intent.

## Fixed DHCP reservations and local DNS

Append these records to a graph containing RIF 3, port 4 and its exact
`10.20.0.2/32` source grant. The two record IDs must be fresh.

```text
reservation 17 4 10.20.0.2 3600
dns 18 3 node 10.20.0.2
```

The port selects the RIF and its subnet. DHCP serves DISCOVER and REQUEST
only to the original port, including broadcast requests. It checks the
Ethernet source, BOOTP hardware address, ports, lengths, magic, options and
requested address. Address zero can request its own configured reservation
without gaining forwarding rights. Other ports in this VRF may not have a
source grant covering that IP. Grant lifetimes are 60 to 86400 seconds.
Removing a reservation stops renewal. Revoke the source grant in the same
transaction to stop forwarding. The configured allocation survives replay.
There is no dynamic reallocation or persistent record of client expiry.
See [RFC 2131](https://www.rfc-editor.org/rfc/rfc2131) and
[RFC 2132](https://www.rfc-editor.org/rfc/rfc2132) for the wire protocol.

UDP/53 replies to the local RIF address use a single uncompressed question
and return the matching A record with TTL zero. The label under `.test`
is 1–23 lowercase ASCII letters or digits. A known name with another type
gets an empty answer. Unknown names are dropped. No upstream resolver
receives tenant names. See [RFC 1035](https://www.rfc-editor.org/rfc/rfc1035).
Both services require MTU at least 576, reject fragmented requests,
apply ACLs and count successful enqueues through `hits ID`. Counters alone
cannot establish guest receipt. The two-guest test uses stock udhcpc,
USR1 renewal and nslookup, checks distinct answers for the same name
under overlapping addresses, then reacquires after controller replay.

Future dynamic pools need an exclusive subnet range, durable expiry and
decline journal, restart reconciliation before allocation and a trusted
clock. Forwarding needs an explicit upstream per VRF, a bounded table
keyed by VRF, RIF, client, generation and query, and timeout and reply
validation. Neither feature is enabled.

## Durable controller

The shipped C `agentctl` controller stores desired state on the host running
the CC socket. No filesystem or POSIX dependency enters a target PD. Build
with `make -C tools/agentctl`; the executable is
`_build/tools/agentctl/agentctl` (or install it with the tool's `make install`).
Deploy managed images with:

```sh
make build TARGET_ARCH=aarch64 GUEST_OS=both VNET_MANAGED_BOOT=1
agentctl --socket /path/cc.sock vnet --state /private/desired.state init
agentctl --socket /path/cc.sock vnet --state /private/desired.state apply 1 configs/vnet/routed-pair.vnet
agentctl --socket /path/cc.sock vnet --state /private/desired.state watch
```

Managed boot quarantines both guest NICs before any controller connection.
They remain disconnected until policy arrives. The controller refuses guest
policy on an image that cannot provide this reboot guarantee. The native
queue retains its existing behavior unless explicitly managed. With no
managed-boot option and empty boot policy, legacy guest networking remains
the default. `VNET_CONFIG=/absolute/policy.h` selects a trusted v2 C boot graph;
invalid boot graphs fail closed. The example header and manifest define the
same two-subnet topology without an external uplink.

`init` creates an empty private store without changing the target. Every edit
requires the current desired generation. A candidate is fully validated,
then written to a private temporary file, fsynced, renamed atomically and its
parent directory fsynced before runtime reconciliation. A process lock
serializes writers. Snapshots use a versioned little-endian encoding and
checksum; corruption or an unknown version is rejected. The checksum detects
corruption, not hostile modification. Keep the store directory private.

```text
vnet --state FILE [--offline] init|status|list|get ID|reconcile|watch
vnet --state FILE [--offline] apply GENERATION MANIFEST
vnet --state FILE [--offline] create GENERATION TYPE FIELDS...
vnet --state FILE [--offline] update GENERATION TYPE ID FIELDS...
vnet --state FILE [--offline] put GENERATION TYPE ID FIELDS...
vnet --state FILE [--offline] delete GENERATION ID
vnet --state FILE [--offline] rename GENERATION VRF_ID NAME
vnet --state FILE [--offline] port up|down GENERATION PORT_ID
vnet --state FILE [--offline] port start GENERATION PORT_ID 0|1
```

Manifest lines (and TYPE/FIELDS for individual CRUD) are:

```text
vrf ID NAME
subnet ID VRF_ID PREFIX/LENGTH
rif ID SUBNET_ID ROUTER_IP MTU ROUTER_MAC
port ID RIF_ID NIC_INDEX NIC_MAC UP START [uplink]
source ID PORT_ID PREFIX/LENGTH
neighbor ID RIF_ID IP PORT_ID
route ID VRF_ID PREFIX/LENGTH RIF_ID NEXT_HOP_IP METRIC forward|blackhole|unreachable
```

For blackhole/unreachable routes use RIF 0 and next-hop `0.0.0.0`.
`create` omits ID and allocates it. `apply` atomically replaces the full graph;
records may reference IDs elsewhere in that graph. Individual deletion
rejects remaining dependencies. Batch graph replacement supports coordinated
detach and route removal. `--offline` durably edits without contacting CC.

JSON distinguishes desired and last observed generation, runtime revision,
object records, bound/required queue masks and the current managed `link_mask`.
The link mask distinguishes a start-disconnected attachment from configured
connection intent; offline link observations are unavailable. `pending` means desired state
exists but realization failed; `drift` means a read-only status found a
mismatch; `waiting_ports` means policy is installed before required queues
bind; `ready` means those queues are bound. It does not prove reachability.
Offline observations are historical. Transport failure returns failure while
preserving durable intent. Run `reconcile` or keep `watch` supervised to retry.
`watch` reloads the store and reconnects each pass, so it survives target
restarts and controller restarts retain the same desired state. No service
manager installation is implicit.

## Control boundary and recovery

`kernel/agentos-root-task/include/contracts/vnet_control.h` defines v2's
64-byte messages. CC alone holds the root-minted management badge. Guest and
native queue badges cannot query or change topology. The AArch64 CC relay
uses `MSG_CC_VNET_CONTROL` (`0x2622`) through the existing host socket and
requires the connection's operator envelope, established by
`MSG_CC_CONNECTION_SYNC`. The target relay holds the management capability;
guest queue capabilities cannot authorize VNET changes.

HELLO establishes a random 128-bit session and abandons incomplete staging.
BEGIN checks the observed runtime revision and durable owner/generation;
sorted PUT records build private staging; COMMIT validates and swaps the
whole graph atomically. Another owner's intent is rejected. Reapplying the
same owner, generation and exact records is idempotent; changed bytes at the
same generation or older generations are rejected. Runtime revisions never
wrap. GET is revision-checked. After reconnect the controller reads state,
compares full records, reconciles, and verifies all realized records. It does
not blindly replay a lost mutation reply.

The durable owner is a single-writer identity, not HA fencing across competing
copies of the same store. Keep one authoritative store and supervised writer.
There is no implicit owner takeover or merge of multiple controllers. Dynamic
ARP/pending state is volatile; desired topology is durable. Queue/carrier
binding is reconciled by the existing root/VMM lifecycle, not persisted guest
handles. Policy replay does not recreate guest VMs.

This replaces the v1 RAM-only API and C boot layout. Rebuild callers and
convert policies to v2. There is no automatic v1 import.
IPv6, overlays, BGP, load balancing and HA are outside
this change.

## Verification

`make test-vnet-host` asserts graph validation, atomic control, authorization,
neighbor resolution, next-hop routing, IP checksum/TTL, ICMP, MTU behavior,
spoof rejection, queue corruption handling and isolation. `make test-vnet-store`
asserts durable snapshot round trips, writer locking, retired IDs, corruption
rejection and process death before/after atomic rename.

`make test-vnet-control` exercises the shipped C CLI and real CC/seL4 control
path. `make test-vnet-two-guest` boots two Linux kernels with independent
emulated NICs, configures their addresses through virtio consoles, and checks
bidirectional ICMP with TTL 63, downstream next-hop/source routing, spoof
rejection, overlapping VRF isolation, guest-observed carrier down/up, managed
boot quarantine, controller replay over a full OS restart, and idempotence.
It creates, reads, updates and deletes a more-specific route while both
guests remain running, asserting changed reachability and unchanged NIC
indices, MACs, addresses and carrier. It also destroys and reconstructs a
guest with fresh queues while retaining the same routing graph and revision.
The fixtures boot unmodified Linux kernels into initramfs shells; this test
does not qualify a multi-user distribution or FreeBSD networking.
It retains both boot logs, controller output, desired store, exact image and
source/image receipt under ignored `_build/evidence/vnet-two-guest-*` directories.
`make gate` and CI's `VNET routing and CRUD with two guest VMs` include these
target tests; the aggregate CI OS-claim check requires the VNET job.
