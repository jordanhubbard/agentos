// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <stdint.h>

// Private QEMU COM1 only. One 12-byte frame per boot. The tick echo
// correlates requests with prompts and has no authentication value.
#define PC99_ADMIT_PREFIX "AOS1"
#define PC99_ADMIT_BYTES 12u
#define PC99_ADMIT_TICKS (UINT64_C(1) << 33)

static inline uint8_t pc99_admit_byte(uint64_t tick, unsigned at)
{
    if (at < 4) return (uint8_t)PC99_ADMIT_PREFIX[at];
    return at < PC99_ADMIT_BYTES ? (uint8_t)(tick >> (8u * (at - 4u))) : 0;
}
