// SPDX-License-Identifier: BSD-2-Clause
#include <assert.h>
#include <stdio.h>
#include "contracts/serial_status_frame.h"

static unsigned comparisons;

static void check(const uint64_t v[12])
{
    const uint64_t *mr = v + 4;
    bool expected = serial_status_frame_valid(v[0], v[1], v[2], v[3], mr) &&
                    (mr[0] != SEL4_ERR_OK || serial_status_idle_slot(mr));
    assert(expected == idle_frame(v[0], v[1], v[2], v[3], mr));
    ++comparisons;
}

int main(void)
{
    uint64_t yes[12] = {SEL4_ERR_OK, 8, 0, 0, SEL4_ERR_OK,
        sizeof(struct serial_reply_status), (UINT64_C(115200) << 32) | SERIAL_OK};
    uint64_t no[12] = {SEL4_ERR_BAD_ARG, 8, 0, 0, SEL4_ERR_BAD_ARG, 4, SERIAL_ERR_BAD_SLOT};
    for (unsigned mask = 0; mask < 16; ++mask) {
        uint64_t v[12];
        for (unsigned j = 0; j < 12; ++j)
            v[j] = (mask >> (j < 4 ? 0 : j <= 6 ? j - 3 : 3)) & 1 ? yes[j] : no[j];
        check(v);
        for (unsigned j = 0; j < 12; ++j) {
            for (unsigned k = 0; k < 64; ++k) {
                v[j] ^= UINT64_C(1) << k;
                check(v);
                v[j] ^= UINT64_C(1) << k;
            }
        }
    }
    assert(comparisons == 12304);
    printf("PASS: %u idle reply comparisons\n", comparisons);
}
