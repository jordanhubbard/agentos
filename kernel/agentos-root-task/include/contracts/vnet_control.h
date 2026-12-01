/* VNET management v1. Trusted control only; packets stay in sDDF queues.
 * Wire: 64 little-endian bytes in eight seL4 MRs, label NET_VIRT_OP_CONTROL.
 * CC forwards the identical request via MSG_CC_VNET_CONTROL. No pointers.
 * Mutations require the exact current global revision (read via any query).
 * Object keys never repeat during a boot. NIC keys are root queue indices.
 * LIST: key is a slot cursor; reply data[28..31] is the next cursor or END.
 * Names occupy data[0..23], NUL terminated. Route data is reserved/zero.
 * NIC attach: parent=VNET key, arg0=IP, arg1=gateway, arg2=UP|START,
 * data[0..5]=guest MAC, data[6..11]=router MAC. GET returns same plus
 * MANAGED/BOUND flags. Detach requires routes through that NIC removed.
 * Route create/update: parent=VNET key, arg0=prefix, arg1=prefix length,
 * arg2=egress NIC. Route GET echoes them. VNET update only changes name.
 * GET/DELETE/UP/DOWN use key; LIST routes may filter by parent (0=all).
 * No implicit cascade, force delete, guest authority, or durable storage. */
#ifndef AGENTOS_VNET_CONTROL_H
#define AGENTOS_VNET_CONTROL_H
#include <stdint.h>
#define VNET_CONTROL_VERSION 1u
#define NET_VIRT_OP_CONTROL 0x2220u
#define VNET_CONTROL_BADGE UINT64_C(0xa0511000)
#define VNET_NAME_BYTES 24u
#define VNET_CURSOR_END UINT32_MAX
#define VNET_NIC_UP 1u
#define VNET_NIC_START_CONNECTED 2u
#define VNET_NIC_MANAGED 4u
#define VNET_NIC_BOUND 8u

enum {
    VNET_CREATE = 1, VNET_GET, VNET_LIST, VNET_UPDATE, VNET_DELETE,
    VNET_NIC_ATTACH, VNET_NIC_DETACH, VNET_NIC_GET, VNET_NIC_LIST,
    VNET_NIC_SET_START, VNET_NIC_SET_UP, VNET_NIC_SET_DOWN,
    VNET_ROUTE_CREATE, VNET_ROUTE_GET, VNET_ROUTE_LIST,
    VNET_ROUTE_UPDATE, VNET_ROUTE_DELETE,
};
enum {
    VNET_OK = 0, VNET_INVALID, VNET_NOT_FOUND, VNET_EXISTS,
    VNET_BUSY, VNET_CONFLICT, VNET_CAPACITY, VNET_DENIED,
    VNET_BAD_VERSION, VNET_BAD_SIZE,
};
typedef struct __attribute__((packed)) {
    uint32_t version, operation, revision, key, parent, arg0, arg1, arg2;
    uint8_t data[32];
} vnet_control_req_t;
typedef struct __attribute__((packed)) {
    uint32_t status, version, revision, key, parent, arg0, arg1, arg2;
    uint8_t data[32];
} vnet_control_reply_t;
_Static_assert(sizeof(vnet_control_req_t) == 64, "VNET request ABI");
_Static_assert(sizeof(vnet_control_reply_t) == 64, "VNET reply ABI");
#endif
