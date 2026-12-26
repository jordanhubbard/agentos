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

int main(void)
{
    _Static_assert(_SEL4_MR_COUNT == 8, "unexpected wire length");
    _Alignas(8) struct { uint32_t pad; sel4_msg_t value; } storage;
    sel4_msg_t *m = &storage.value;
    assert((uintptr_t)m % 8 == 4);
    for (unsigned n = 0; n < 256; ++n) {
        m->opcode = UINT32_MAX - n;
        m->length = n == 255 ? UINT32_MAX : n;
        for (unsigned j = 0; j < sizeof m->data; ++j)
            m->data[j] = n + 137 * j;
        sel4_msg_t expected = *m;
        _sel4_msg_to_mrs(m);
        assert(words[0] == m->opcode && words[1] == m->length);
        for (unsigned j = 0; j < sizeof m->data; ++j)
            assert((uint8_t)(words[2 + j/8] >> (8*(j%8))) == m->data[j]);
        memset(m, 0, sizeof *m);
        _sel4_mrs_to_msg(m);
        if (expected.length > sizeof m->data) expected.length = sizeof m->data;
        assert(!memcmp(m, &expected, sizeof expected));
    }
    puts("PASS 256 full serial IPC buffer comparisons at 4-byte alignment");
}
