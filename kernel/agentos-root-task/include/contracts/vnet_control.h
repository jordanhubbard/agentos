/* VNET v2: capability-authorized, atomic desired topology replacement.
 * 64 little-endian bytes in seL4 MRs, NET_VIRT_OP_CONTROL label. CC relays
 * identical bytes via MSG_CC_VNET_CONTROL; packet data remains in queues.
 * HELLO installs a fresh caller-generated 128-bit session token, invalidating
 * staging (not live state). All other calls require that token. A reconnect
 * must HELLO/read/reconcile; never blindly retry a mutation after lost reply.
 * BEGIN: id=observed runtime revision; kind=expected record count;
 * parent/a=desired generation low/high; b=topology hash; c..f=owner UUID.
 * PUT appends one record in increasing ID order. COMMIT validates all records
 * and dependencies before one atomic replacement. Old generation or changed
 * bytes at an already applied generation are rejected for the same owner.
 * STATUS returns id=runtime revision, kind=count, parent/a=generation,
 * b=hash, c..f=owner UUID, g low8=bound transport mask, bits8..15=current
 * managed link-up mask, high16=immutable
 * managed boot quarantine mask. GET id=record index,
 * kind=expected revision (0=latest). End is NOT_FOUND.
 * HITS: id=ACL, RULE, RESERVATION or DNS ID, kind=required runtime revision. Reply a,b =
 * saturating decision count low/high since graph replacement.
 * Object references are durable IDs chosen by the controller; 0 is null.
 * An existing owner cannot be replaced by another controller implicitly.
 */
#ifndef AGENTOS_VNET_CONTROL_H
#define AGENTOS_VNET_CONTROL_H
#include <stdint.h>
#define VNET_CONTROL_VERSION 2u
#define NET_VIRT_OP_CONTROL 0x2220u
#define VNET_CONTROL_BADGE UINT64_C(0xa0511000)
#define VNET_NAME_BYTES 24u
#define VNET_MAX_OBJECTS 96u
#define VNET_PORT_UP 1u
#define VNET_PORT_START 2u
#define VNET_PORT_UPLINK 4u
#define VNET_ROUTE_FORWARD 0u
#define VNET_ROUTE_BLACKHOLE 1u
#define VNET_ROUTE_UNREACHABLE 2u
#define VNET_INGRESS 1u
#define VNET_EGRESS 2u
/* Fields not specified below must be zero. MACs occupy c,d as six LE bytes.
 * VRF: name in a..f (NUL-terminated, padded), parent=0.
 * SUBNET: parent=VRF, a=network prefix, b=prefix length.
 * RIF: parent=SUBNET, a=router IPv4, b=MTU (68..2034), c,d=router MAC.
 * PORT: parent=RIF, a=root queue index, b=UP|START[|UPLINK], c,d=guest MAC,
 * e=connection command sequence. Change e to reassert UP after attachment;
 * changes to START alone preserve current connection state.
 * SOURCE: parent=PORT, a=allowed source prefix, b=length (multiple allowed).
 * NEIGHBOR: parent=RIF, a=on-link neighbor IP, b=PORT ID (MAC from port).
 * ROUTE: parent=VRF, a=destination prefix, b=length, c=egress RIF ID,
 * d=on-link next-hop IPv4 (0=destination/on-link), e=metric, f=route type.
 * Connected routes are derived from RIF subnets; never reference guest NICs.
 * ACL: parent=VRF/RIF/PORT, a=direction, b=default (0 deny, 1 allow).
 * RULE: parent=ACL, a/b=source prefix/length, c/d=destination prefix/length,
 * e=unique priority (lowest first), f=IP protocol (0 any), g=0 deny/1 allow.
 * First match per ACL, all applicable ACLs must allow in ascending ACL ID.
 * Absent ACL allows. Check IPv4 after source validation and before delivery,
 * including each fragment independently. ARP retains separate validation.
 * RESERVATION: parent=PORT, a=exclusive on-link IPv4, b=lease seconds
 * (60..86400). One fixed reservation per port. No dynamic allocation.
 * DNS: parent=RIF, a=local A record, b..g=lowercase label under .test
 * (1..23 letters/digits, NUL padded). No upstream queries or caching.
 * Service hits count replies enqueued. Scope follows port/RIF/subnet/VRF.
 */
enum {
  VNET_VRF = 1,
  VNET_SUBNET,
  VNET_RIF,
  VNET_PORT,
  VNET_SOURCE,
  VNET_NEIGHBOR,
  VNET_ROUTE,
  VNET_ACL,
  VNET_RULE,
  VNET_RESERVATION,
  VNET_DNS
};
enum {
  VNET_HELLO = 1,
  VNET_STATUS,
  VNET_GET,
  VNET_BEGIN,
  VNET_PUT,
  VNET_COMMIT,
  VNET_ABORT,
  VNET_HITS
};
enum {
  VNET_OK = 0,
  VNET_INVALID,
  VNET_NOT_FOUND,
  VNET_EXISTS,
  VNET_BUSY,
  VNET_CONFLICT,
  VNET_CAPACITY,
  VNET_DENIED,
  VNET_BAD_VERSION,
  VNET_BAD_SIZE
};
typedef struct {
  uint32_t id, kind, parent, a, b, c, d, e, f, g;
} vnet_object_t;
typedef struct __attribute__((packed)) {
  uint32_t version, operation, token[4];
  vnet_object_t object;
} vnet_control_req_t;
typedef struct __attribute__((packed)) {
  uint32_t status, version, token[4];
  vnet_object_t object;
} vnet_control_reply_t;
_Static_assert(sizeof(vnet_object_t) == 40, "VNET object ABI");
_Static_assert(sizeof(vnet_control_req_t) == 64, "VNET request ABI");
_Static_assert(sizeof(vnet_control_reply_t) == 64, "VNET reply ABI");
#endif
