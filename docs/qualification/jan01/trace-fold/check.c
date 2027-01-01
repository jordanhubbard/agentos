// SPDX-License-Identifier: BSD-2-Clause
#include <assert.h>
#include <stdio.h>
#define AGENTOS_TEST_HOST 1
#include "contracts/serial_status_frame.h"
// Test the SDK-generated constructor without importing Arm syscalls.
typedef uint64_t seL4_Uint64;
#define LIBSEL4_INLINE_FUNC static inline
#define CONST
#define seL4_DebugAssert assert
#include "info.inc"

static bool shortcut(seL4_MessageInfo_t info, const uint64_t mr[8])
{
    const uint64_t a = mr[0], b = mr[1], c = mr[2], d = mr[3];
#include "fold.inc"
    return mismatch == 0;
}

int main(void)
{
    seL4_MessageInfo_t info = seL4_MessageInfo_new(SEL4_ERR_OK, 0, 0, 8);
    uint64_t reply[8] = {SEL4_ERR_OK, sizeof(struct serial_reply_status),
                         (UINT64_C(115200) << 32) | SERIAL_OK};
    assert(shortcut(info, reply));
    for (unsigned i = 0; i < 64; ++i) {
        uint64_t mask = UINT64_C(1) << i;
        info.words[0] ^= mask;
        assert(!shortcut(info, reply));
        info.words[0] ^= mask;
        for (unsigned j = 0; j < 8; ++j) {
            reply[j] ^= mask;
            assert(!shortcut(info, reply));
            reply[j] ^= mask;
        }
    }
    info = seL4_MessageInfo_new(SEL4_ERR_BAD_ARG, 0, 0, 8);
    const uint64_t denied[8] = {SEL4_ERR_BAD_ARG, 4, SERIAL_ERR_BAD_SLOT};
    assert(!shortcut(info, denied));
    assert(serial_status_frame_valid(SEL4_ERR_BAD_ARG, 8, 0, 0, denied));
    puts("PASS: exact success, 576 one-bit mismatches and denial fallback");
}
