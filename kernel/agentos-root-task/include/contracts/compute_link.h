/* SPDX-License-Identifier: BSD-2-Clause */
#pragma once
#include <stdint.h>

/* Private, single-session Arm virt test link. Little endian, one outstanding
 * stencil tile. Only the local gateway holds the network credential. */
enum {
    AOS_LINK_WORDS = 96,
    AOS_LINK_POINTS = 2303,
    AOS_LINK_MAPS = 6,
    AOS_LINK_RANGES = 24,
    AOS_LINK_MAGIC = 0x314d3543,
    /* Reserved offset on a zero-map, zero-count signed control request. */
    AOS_LINK_RETIRE = 0x49544552,
};
struct aos_link_request {
    uint32_t magic, sequence, map, offset, count;
    uint32_t input[AOS_LINK_WORDS];
};
_Static_assert(sizeof(struct aos_link_request) == 404, "compute link ABI");

/* The entire fixed frame is authenticated on signed links. Every unused
 * word must be zero, including all 96 words of an end request. */
static inline int aos_link_input_valid(const struct aos_link_request *req)
{
    if (req->count > AOS_LINK_WORDS) return 0;
    for (unsigned i = 0; i < req->count; ++i)
        if (req->input[i] >> 24) return 0;
    for (unsigned i = req->count; i < AOS_LINK_WORDS; ++i)
        if (req->input[i]) return 0;
    return 1;
}

/* Receiver-private state, never mapped into a child or sent on the wire.
 * A map may arrive out of offset order. Validate before changing history
 * so even an invalid first request for the next map cannot erase it. */
struct aos_link_history {
    uint32_t map, used;
    struct {
        uint32_t start, end;
    } ranges[AOS_LINK_RANGES];
};

static inline int aos_link_admit(struct aos_link_history *history,
                                 const struct aos_link_request *req)
{
    if (!req->map || req->map > AOS_LINK_MAPS ||
        req->map < history->map || req->map > history->map + 1 ||
        (!history->used && req->map == history->map) ||
        !req->count || req->count > AOS_LINK_WORDS ||
        req->offset > AOS_LINK_POINTS - req->count)
        return 0;
    if (!aos_link_input_valid(req)) return 0;
    unsigned used = req->map == history->map ? history->used : 0;
    if (used >= AOS_LINK_RANGES) return 0;
    uint32_t end = req->offset + req->count;
    for (unsigned i = 0; i < used; ++i)
        if (req->offset < history->ranges[i].end &&
            history->ranges[i].start < end)
            return 0;
    history->ranges[used].start = req->offset;
    history->ranges[used].end = end;
    history->map = req->map;
    history->used = used + 1;
    return 1;
}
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
#endif

/* The UART gateway decodes its text payload into the same response
 * representation for validation. No binary header is sent on UART. */
/* FAILED terminates a session after a dispatched child was torn down.
 * Unlike REJECT, the work was admitted. Never reuse this session. */
enum { AOS_LINK_REJECT = 1, AOS_LINK_OK, AOS_LINK_END, AOS_LINK_FAILED,
       AOS_LINK_RETIRED };
struct aos_link_response {
    uint32_t magic, status, sequence, map, offset, count;
    uint8_t output[AOS_LINK_WORDS];
};
_Static_assert(sizeof(struct aos_link_response) == 120, "compute reply ABI");

/* A denial echoes the submitted count, even if that count was invalid.
 * Only a successful tile carries output bytes. */
static inline int aos_link_output_valid(const struct aos_link_response *rep)
{
    unsigned used = 0;
    if (rep->status == AOS_LINK_OK || rep->status == AOS_LINK_FAILED) {
        if (!rep->count || rep->count > AOS_LINK_WORDS) return 0;
        if (rep->status == AOS_LINK_OK) used = rep->count;
    } else if (rep->status == AOS_LINK_RETIRED) {
        if (rep->sequence != 1 || rep->map || rep->offset != AOS_LINK_RETIRE ||
            rep->count) return 0;
    } else if (rep->status != AOS_LINK_REJECT &&
               (rep->status != AOS_LINK_END || rep->count)) {
        return 0;
    }
    for (unsigned i = used; i < AOS_LINK_WORDS; ++i)
        if (rep->output[i]) return 0;
    return 1;
}

/* After checking transport, echoed fields and frame padding, compare every
 * active sample with the private request before copying any result. */
static inline int aos_link_stencil_matches(const struct aos_link_request *req,
                                           const struct aos_link_response *rep)
{
    if (rep->status != AOS_LINK_OK || !req->count ||
        rep->count != req->count || req->count > AOS_LINK_WORDS) return 0;
    for (unsigned i = 0; i < req->count; ++i) {
        uint32_t v = req->input[i];
        if ((v >> 24) || rep->output[i] !=
            ((v & 255u) + 2u * ((v >> 8) & 255u) + (v >> 16)) / 4u)
            return 0;
    }
    return 1;
}
#ifdef CM5_AUTH
/* Lab bootstrap over a private trusted channel. Never transmit on Ethernet.
 * The launcher supplies different Ed25519 key pairs per direction per boot. */
/* The old little-endian slot word is unchanged for ordinary boots.
 * Only the private launcher may seed a completed prefix. It cannot seed
 * the final map, so END still requires an actual accepted request. */
/* A parked parent authenticates refusal probes only. It cannot execute
 * work, consume the final map or report completion. */
/* The trusted launcher selects the fixed workload before any Ethernet
 * traffic. Older receivers reject this mode. It includes fresh boots
 * and restores with a completed prefix. */
enum { AOS_LINK_RESUME = 0x5243, AOS_LINK_PARKED = 0x5043, AOS_LINK_STENCIL = 0x5343 };
static inline int aos_link_retire_valid(unsigned mode, const struct aos_link_request *r)
{
    return mode == AOS_LINK_PARKED && r->magic == AOS_LINK_MAGIC &&
           r->sequence == 1 && !r->map && r->offset == AOS_LINK_RETIRE &&
           !r->count && aos_link_input_valid(r);
}
struct aos_link_keys {
    uint8_t slot, prior_maps;
    uint16_t mode;
    uint8_t seed[32], peer[32];
};
static inline int aos_link_boot_valid(const struct aos_link_keys *keys)
{
    if (keys->slot >= 6 || keys->prior_maps >= AOS_LINK_MAPS) return 0;
    if (keys->mode == AOS_LINK_STENCIL) return 1;
    if (keys->mode == AOS_LINK_PARKED) return !keys->prior_maps;
    return keys->mode == (keys->prior_maps ? AOS_LINK_RESUME : 0);
}

/* Reconstruct a periodic tile from the initial condition, independent
 * of work done on other boards. Shrink one halo per previous step. */
static inline int aos_link_stencil_words(uint32_t map, uint32_t offset,
                                         uint32_t count, uint32_t *words)
{
    if (!map || map > AOS_LINK_MAPS || !count || count > AOS_LINK_WORDS ||
        offset > AOS_LINK_POINTS - count) return 0;
    uint8_t window[AOS_LINK_WORDS + 2 * AOS_LINK_MAPS];
    unsigned width = count + 2 * map;
    for (unsigned j = 0; j < width; ++j) {
        unsigned i = (offset + AOS_LINK_POINTS - map + j) % AOS_LINK_POINTS;
        window[j] = (i * 73u + i / 11u) % 251u;
    }
    for (; width > count + 2; width -= 2)
        for (unsigned j = 0; j < width - 2; ++j)
            window[j] = (window[j] + 2 * window[j + 1] + window[j + 2]) / 4;
    for (unsigned j = 0; j < count; ++j)
        words[j] = window[j] | (window[j + 1] << 8) | (window[j + 2] << 16);
    return 1;
}

static inline int aos_link_stencil_admit(struct aos_link_history *history,
                                        const struct aos_link_request *req)
{
    uint32_t words[AOS_LINK_WORDS];
    if (req->offset >= AOS_LINK_POINTS || req->offset % AOS_LINK_WORDS) return 0;
    unsigned left = AOS_LINK_POINTS - req->offset;
    if (req->count != (left < AOS_LINK_WORDS ? left : AOS_LINK_WORDS) ||
        !aos_link_stencil_words(req->map, req->offset, req->count, words)) return 0;
    for (unsigned i = 0; i < req->count; ++i)
        if (req->input[i] != words[i]) return 0;
    return aos_link_admit(history, req);
}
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
