// SPDX-License-Identifier: BSD-2-Clause
// Compare the private receiver with the stock decoder and caller policy.
#include <assert.h>
#include <stdio.h>
#define AGENTOS_TEST_HOST 1
#include "contracts/serial_status_frame.h"

static unsigned comparisons, accepted;
static void check(const uint64_t frame[12])
{
    const uint64_t *mr = frame + 4;
    const bool valid = serial_status_frame_valid(frame[0], frame[1], frame[2], frame[3], mr);
    for (unsigned deny = 0; deny < 2; ++deny) {
        const bool expected = valid && (deny ? mr[0] == SEL4_ERR_BAD_ARG :
            mr[0] == SEL4_ERR_OK && serial_status_idle_slot(mr));
        const bool actual = serial_status_expected_idle(deny, frame[0], frame[1],
                                                       frame[2], frame[3], mr);
        assert(actual == expected);
        accepted += actual;
        ++comparisons;
    }
}

int main(void)
{
    const uint64_t ok[12] = { SEL4_ERR_OK, 8, 0, 0, SEL4_ERR_OK,
        sizeof(struct serial_reply_status), (UINT64_C(115200) << 32) | SERIAL_OK };
    const uint64_t bad[12] = { SEL4_ERR_BAD_ARG, 8, 0, 0, SEL4_ERR_BAD_ARG,
        4, SERIAL_ERR_BAD_SLOT };
    // Independently substitute the four fields that differ, including
    // coherent label/opcode substitutions. Flip each transport bit too.
    for (unsigned mask = 0; mask < 16; ++mask) {
        uint64_t frame[12];
        for (unsigned j = 0; j < 12; ++j) {
            unsigned bit = j >= 4 && j <= 6 ? j - 3 : 0;
            frame[j] = (mask >> bit) & 1 ? bad[j] : ok[j];
        }
        check(frame);
        for (unsigned j = 0; j < 12; ++j) {
            for (unsigned k = 0; k < 64; ++k) {
                frame[j] ^= UINT64_C(1) << k;
                check(frame);
                frame[j] ^= UINT64_C(1) << k;
            }
        }
    }
    assert(comparisons == 24608 && accepted == 8);
    printf("PASS: %u fixed STATUS comparisons, %u accepted\n", comparisons, accepted);
}
