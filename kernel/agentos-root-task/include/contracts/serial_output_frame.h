// SPDX-License-Identifier: BSD-2-Clause
#pragma once

#include <stdbool.h>
#include "../sel4_msg_types.h"
#include "serial_contract.h"

/* Arm log collector OPEN and WRITE. Only decode a value after checking
 * the entire transport. Other errors are unconfirmed output too. */
static inline bool serial_output_frame_valid(uint64_t label, uint64_t words,
        uint64_t caps, uint64_t unwrapped, const uint64_t mr[8])
{
    _Static_assert(sizeof(struct serial_reply_open) == 8 &&
                   sizeof(struct serial_reply_write) == 8, "PL011 output ABI");
    if (words != 8 || caps || unwrapped || label != mr[0] ||
        (mr[3] | mr[4] | mr[5] | mr[6] | mr[7])) return false;
    if (label == SEL4_ERR_BAD_ARG)
        return mr[1] == 4 && mr[2] == SERIAL_ERR_BAD_SLOT;
    if (mr[1] != 8) return false;
    return (label == SEL4_ERR_OK && (uint32_t)mr[2] == SERIAL_OK) ||
           (label == SEL4_ERR_BUSY && (uint32_t)mr[2] == SERIAL_ERR_UNAVAILABLE);
}
