// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <stdint.h>
#include <arm_admission.h>

// Private QEMU transport only. One outstanding fixed-size frame. No
// retries. A syntactically valid command consumes its sequence even
// on policy refusal. Start at 1 and never wrap during this boot.
// Sequence 255 is reserved for STATUS and STOP. Only success with
// an idle slot consumes this final sequence. START returns REFUSED
// with a zeroed payload.
// XOR of all bytes is zero for error detection only.
enum { PORT_VERSION = 1, INVALID_FRAME = 0x80, WRONG_SEQUENCE = 0x81 };
typedef struct __attribute__((packed)) {
    uint8_t version, seq, op, worker, epoch, reserved[2], check;
} arm_request_t;
typedef struct __attribute__((packed)) {
    uint8_t version, seq, result, active, epoch, retired;
    uint8_t counters[4][8]; // Little-endian progress[2], denials[2].
    uint8_t check;
} arm_reply_t;
_Static_assert(sizeof(arm_request_t) == 8 && sizeof(arm_reply_t) == 39, "port ABI");
