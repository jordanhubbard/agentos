/* SPDX-License-Identifier: BSD-2-Clause */
#pragma once
#include <stdint.h>

/* Private, single-session Arm virt test link. Little endian, one outstanding
 * stencil tile. Only the local gateway holds the network credential. */
enum {
    AOS_LINK_WORDS = 96,
    AOS_LINK_POINTS = 2303,
    AOS_LINK_MAPS = 6,
    AOS_LINK_MAGIC = 0x314d3543,
};
struct aos_link_request {
    uint32_t magic, sequence, map, offset, count;
    uint32_t input[AOS_LINK_WORDS];
};
_Static_assert(sizeof(struct aos_link_request) == 404, "compute link ABI");
#define AOS_LINK_READY "CM5_READY 1"
#define AOS_LINK_DENIED "CM5_DENIED"
#define AOS_LINK_RESULT "CM5_RESULT "
#define AOS_LINK_DONE "CM5_DONE "

/* Lab Ethernet only. Each isolated wire reuses the same addresses.
 * net_pd translates the client source (03) to the physical NIC (01).
 * The fixed-size payload starts immediately after the 14-byte header.
 * Use byte copies for unaligned integers. */
#if defined(AGENTOS_TILE_NET) || defined(CM5_ETHERNET)
static const uint8_t aos_to_board[14] = {2,0,0,0,0,3, 2,0,0,0,0,4, 0x88,0xb5};
static const uint8_t aos_to_gateway[14] = {2,0,0,0,0,4, 2,0,0,0,0,3, 0x88,0xb5};
static const uint8_t aos_from_nic[14] = {2,0,0,0,0,4, 2,0,0,0,0,1, 0x88,0xb5};
enum { AOS_LINK_REJECT = 1, AOS_LINK_OK, AOS_LINK_END };
struct aos_link_response {
    uint32_t magic, status, sequence, map, offset, count;
    uint8_t output[AOS_LINK_WORDS];
};
_Static_assert(sizeof(struct aos_link_response) == 120, "compute reply ABI");
#endif

#ifdef CM5_AUTH
/* Lab bootstrap over a private trusted channel. Never transmit on Ethernet.
 * The launcher supplies different Ed25519 key pairs per direction per boot. */
struct aos_link_keys {
    uint32_t slot;
    uint8_t seed[32], peer[32];
};
enum { AOS_SIGN_REQUEST = 0x31513543, AOS_SIGN_RESPONSE = 0x31523543 };
struct aos_signed_request {
    uint32_t domain, slot, number;
    struct aos_link_request body;
    uint8_t signature[64];
};
struct aos_signed_response {
    uint32_t domain, slot, number;
    struct aos_link_response body;
    uint8_t signature[64];
};
_Static_assert(sizeof(struct aos_link_keys) == 68, "bootstrap ABI");
_Static_assert(sizeof(struct aos_signed_request) == 480, "signed request ABI");
_Static_assert(sizeof(struct aos_signed_response) == 196, "signed response ABI");
#endif
