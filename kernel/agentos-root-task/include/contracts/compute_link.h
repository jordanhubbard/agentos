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
