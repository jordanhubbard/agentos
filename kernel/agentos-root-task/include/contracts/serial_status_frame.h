// SPDX-License-Identifier: BSD-2-Clause
#pragma once

#include <stdbool.h>
#include "../sel4_msg_types.h"
#include "serial_contract.h"

/* Full PL011 STATUS request. The caller supplies the STATUS opcode
 * and slot only. Never copy unused client bytes into another PD. */
static inline void serial_status_request(uint32_t opcode, uint32_t slot, volatile uint64_t mr[8])
{
    _Static_assert(sizeof(struct serial_req_status) == 4, "PL011 status request ABI");
    mr[0] = opcode;
    mr[1] = sizeof(struct serial_req_status);
    mr[2] = slot;
    for (unsigned i = 3; i < 8; ++i) mr[i] = 0;
}

/* A malformed envelope fails before slot lookup. Even an error carries
 * eight words, none of which may retain data from an earlier caller. */
static inline bool serial_status_rejected(uint64_t label, uint64_t words,
        uint64_t caps, uint64_t unwrapped, const uint64_t mr[8])
{
    if (label != SEL4_ERR_BAD_ARG || words != 8 || caps || unwrapped ||
        mr[0] != label) return false;
    for (unsigned i = 1; i < 8; ++i)
        if (mr[i]) return false;
    return true;
}

/* Arm PL011 STATUS replies have a fixed eight-word transport even for
 * BAD_SLOT. Inspect raw words before generic IPC narrowing or clamping.
 * Counters, baud and flags are data, checked separately by the consumer. */
static inline bool serial_status_frame_valid(uint64_t label, uint64_t words,
        uint64_t caps, uint64_t unwrapped, const uint64_t mr[8])
{
    _Static_assert(sizeof(struct serial_reply_status) == 20, "PL011 status ABI");
    if (words != 8 || caps || unwrapped || label != mr[0] ||
        (mr[5] | mr[6] | mr[7])) return false;
    if (label == SEL4_ERR_OK)
        return mr[1] == sizeof(struct serial_reply_status) &&
               (uint32_t)mr[2] == SERIAL_OK && !(mr[4] >> 32);
    return label == SEL4_ERR_BAD_ARG && mr[1] == 4 &&
           mr[2] == SERIAL_ERR_BAD_SLOT && !(mr[3] | mr[4]);
}

/* Additional invariant for a validated STATUS reply from the fixed
 * pressure probe. Its private slot has no RX grant or writes during the
 * measurement. The collector transmits through a different slot. */
static inline bool serial_status_idle_slot(const uint64_t mr[8])
{
    return mr[2] == ((UINT64_C(115200) << 32) | SERIAL_OK) &&
           (mr[3] | mr[4]) == 0;
}
