// SPDX-License-Identifier: BSD-2-Clause
// Exercise only the IPC buffer codecs. The paired boots exercise seL4.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#define AGENTOS_TEST_HOST 1
static uint64_t words[8];
static void microkit_mr_set(unsigned i, uint64_t x) { assert(i < 8); words[i] = x; }
static uint64_t microkit_mr_get(unsigned i) { assert(i < 8); return words[i]; }
#include "sel4_ipc.h"
#include "encoder.h"

int main(void)
{
    _Static_assert(_SEL4_MR_COUNT == 8, "wire size");
    for (unsigned n = 0; n < 256; ++n) {
        for (unsigned len = 0; len <= 20; len += 4) {
            sel4_msg_t reply = {.opcode = UINT32_MAX - n, .length = len};
            memset(reply.data, 0xa5, sizeof reply.data);
            for (unsigned i = 0; i < len; ++i) reply.data[i] = n + 137 * i;
            memset(words, 0xff, sizeof words);
            serial_reply_mrs(&reply);
            sel4_msg_t actual;
            _sel4_mrs_to_msg(&actual);
            uint64_t encoded[8];
            memcpy(encoded, words, sizeof words);
            memset(reply.data + len, 0, sizeof reply.data - len);
            assert(!memcmp(&reply, &actual, sizeof reply));
            _sel4_msg_to_mrs(&reply);
            assert(!memcmp(words, encoded, sizeof words));
        }
    }
    puts("PASS 1536 full frames with poisoned register and payload tails");
}
