# NetService — Network Device Service Contract (Device Abstraction Layer)

## Overview

NetService is the device-abstraction-layer (DAL) contract for network access
in agentOS. The canonical `net_pd` implementation owns host network hardware
and exposes raw Ethernet packet I/O to `net_virt`. Direct access
to physical or host virtio-net transports from a VMM is prohibited.

## Status

**IMPLEMENTED.** Version 2 documents the established `MSG_NET_*` raw-device
wire values and the shared-memory offset returned by `RAW_OPEN`. The legacy
vNIC/ACL opcodes remain reserved for compatibility.

## Protection Domain

`net_pd`, implemented by `services/net-service/net_pd.c`.

On QEMU AArch64, `net_pd` exclusively owns the page-isolated host virtio-net
transport on bus.16 and a private DMA frame. Only the network virtualizer
calls `RAW_SEND` and `RAW_RECV`. Guest VMMs and native clients use
queues through the virtualizer. See the [TCB inventory](../../docs/TCB.md)
for shared frame and endpoint ownership.

The driver signals the bound notification of `net_virt` with
`NET_VIRT_DRIVER_WAKE_BADGE`. Signals can coalesce with client kicks.
The mux drains pending frames and signals each receiving VMM through
its own bound notification. The driver holds no VMM or mux endpoint.
The legacy VMM loop still recognizes label 0x2110 from endpoint holders.
The driver never sends that label. It conveys no authority to open a
channel or access a buffer.

## Operations

| Opcode | Description |
|--------|-------------|
| `NET_SVC_OP_RAW_OPEN`     | Open the canonical physical interface |
| `NET_SVC_OP_RAW_CLOSE`    | Close a raw interface handle |
| `NET_SVC_OP_RAW_SEND`     | Send an Ethernet frame from shared memory |
| `NET_SVC_OP_RAW_RECV`     | Receive an Ethernet frame into shared memory |
| `NET_SVC_OP_RAW_STATUS`   | Query link and packet counters |
| `NET_SVC_OP_RAW_CONFIGURE`| Configure MTU and flags |
| `NET_SVC_EVENT_RX_READY`  | Legacy label reserved for compatibility |
| `NET_SVC_OP_VNIC_CREATE`  | Create virtual NIC |
| `NET_SVC_OP_VNIC_DESTROY` | Destroy virtual NIC |
| `NET_SVC_OP_SEND`         | Transmit packet via shmem |
| `NET_SVC_OP_RECV`         | Receive packet into shmem |
| `NET_SVC_OP_BIND`         | Bind port to vNIC |
| `NET_SVC_OP_CONNECT`      | Connect to remote endpoint |
| `NET_SVC_OP_STATUS`       | vNIC and global status |
| `NET_SVC_OP_SET_ACL`      | Update ACL flags |
| `NET_SVC_OP_HTTP_POST`    | High-level HTTP POST proxy |

## Source Files

- `contracts/net-service/interface.h` — DAL-style opcode listing
- `contracts/net-server/interface.h` — packed struct wire protocol
- `kernel/agentos-root-task/include/net_server.h` — authoritative OP_NET_* values
- `services/net-service/net_pd.c` — canonical device implementation
