/* SPDX-License-Identifier: BSD-2-Clause */
#pragma once
#include "contracts/child_spawn_contract.h"
#include <stdint.h>

/* One tile per freshly endowed frame. Reserve the existing spawn handshake
 * at the start of each half. Neither side accepts pointers over this ABI. */
enum {
    AOS_TILE_WORDS = 480,
    AOS_TILE_POINTS = 7679,
    AOS_TILE_PROBES = 4,
    AOS_TILE_REQUEST = 64,
    AOS_TILE_REPLY = AOS_CHILD_SPAWN_RESP_OFF + 64,
    AOS_TILE_OK = 1,
    AOS_TILE_DENIED = 2,
};
struct aos_tile {
    uint32_t generation, offset, count, status;
    uint32_t words[AOS_TILE_WORDS];
};
_Static_assert(AOS_TILE_REQUEST + sizeof(struct aos_tile) <= AOS_CHILD_SPAWN_RESP_OFF,
               "tile request overlaps spawn response");
_Static_assert(AOS_TILE_REPLY + sizeof(struct aos_tile) <= 4096, "tile exceeds frame");
_Static_assert(AOS_TILE_PROBES + 6 * ((AOS_TILE_POINTS + AOS_TILE_WORDS - 1) /
               AOS_TILE_WORDS) == AOS_CHILD_GENERATIONS, "native workload coverage");

static inline int aos_tile_valid(uint64_t generation, uint32_t tag, uint32_t offset,
                                 uint32_t count)
{
    return generation && generation <= AOS_CHILD_GENERATIONS && tag == generation &&
           count && count <= AOS_TILE_WORDS && offset <= AOS_TILE_POINTS - count;
}

/* The parent has already checked identity, withdrawn the child's mapping
 * and deleted its frame slot. Re-read only under exclusive ownership.
 * Validate the entire reply against the parent's private packed samples
 * before modifying any output, including on a short final tile. */
static inline int aos_tile_copy_stencil(const volatile struct aos_tile *reply,
                                        const uint32_t *input, uint32_t *output,
                                        uint32_t count)
{
    if (!count || count > AOS_TILE_WORDS || reply->count != count) return 0;
    for (uint32_t i = 0; i < count; ++i) {
        uint32_t v = input[i];
        if ((v >> 24) || reply->words[i] !=
            ((v & 255u) + 2u * ((v >> 8) & 255u) + (v >> 16)) / 4u)
            return 0;
    }
    for (uint32_t i = count; i < AOS_TILE_WORDS; ++i)
        if (reply->words[i]) return 0;
    for (uint32_t i = 0; i < count; ++i)
        output[i] = reply->words[i];
    return 1;
}
