// SPDX-License-Identifier: BSD-2-Clause
// Exercise the real fixed-width codec with a host register bank. No kernel IPC.
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static uint64_t registers[8];
static unsigned writes, reads;

static void microkit_mr_set(unsigned i, uint64_t value)
{
    assert(i < 8 && !(writes & (1u << i)));
    writes |= 1u << i;
    registers[i] = value;
}

static uint64_t microkit_mr_get(unsigned i)
{
    assert(i < 8 && !(reads & (1u << i)));
    reads |= 1u << i;
    return registers[i];
}

#include "sel4_ipc.h"

static void check_frame(sel4_msg_t *msg, const uint32_t *before, const uint32_t *after)
{
    const uint32_t left = *before, right = *after;
    for (unsigned seed = 0; seed < 256; seed++) {
        for (unsigned length = 0; length <= 49; length++) {
            msg->opcode = UINT32_MAX - seed;
            msg->length = length;
            for (unsigned i = 0; i < 48; i++)
                msg->data[i] = (uint8_t)(seed + 37 * i);

            reads = writes = 0;
            _sel4_msg_to_mrs(msg);
            assert(writes == 0xff && reads == 0);
            assert(msg->opcode == UINT32_MAX - seed && msg->length == length);
            assert(registers[0] == UINT32_MAX - seed && registers[1] == length);
            for (unsigned i = 0; i < 48; i++) {
                assert(msg->data[i] == (uint8_t)(seed + 37 * i));
                assert((uint8_t)(registers[2 + i / 8] >> (8 * (i % 8))) == msg->data[i]);
            }
            assert(*before == left && *after == right);

            // Supply distinct input to catch decoders that retain request data.
            for (unsigned i = 2; i < 8; i++)
                registers[i] = ~registers[i];
            registers[0] = seed;
            if (length == 49) registers[1] = UINT32_MAX;
            memset(msg, 0, sizeof(*msg));
            _sel4_mrs_to_msg(msg);
            assert(reads == 0xff && msg->opcode == seed);
            assert(msg->length == (length > 48 ? 48 : length));
            for (unsigned i = 0; i < 48; i++)
                assert(msg->data[i] == (uint8_t)~(seed + 37 * i));
            assert(*before == left && *after == right);
        }
    }
}

int main(void)
{
    _Static_assert(_SEL4_MR_COUNT == 8, "host IPC word count");
    // Both payload offsets are legal, including on strict-alignment targets.
    _Alignas(8) struct {
        uint32_t before;
        sel4_msg_t offset;
        uint32_t between;
        sel4_msg_t aligned;
        uint32_t after;
    } frame = { .before = 0xdecafbad, .between = 0x12345678, .after = 0xabcdef01 };
    assert((uintptr_t)frame.offset.data % 8 == 4);
    assert((uintptr_t)frame.aligned.data % 8 == 0);
    check_frame(&frame.offset, &frame.before, &frame.between);
    check_frame(&frame.aligned, &frame.between, &frame.after);
    puts("IPC codec: 25600 fixed-width vectors passed");
    return 0;
}
