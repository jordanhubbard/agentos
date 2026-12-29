// SPDX-License-Identifier: BSD-2-Clause
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "mask.h"

int main(void)
{
    for (unsigned slot = 0; slot < 8; ++slot)
        for (unsigned value = 0; value < 256; ++value) {
            char ref[64];
            uint64_t mask = 0;
            for (unsigned i = 0; i < 64; ++i) {
                unsigned octet = i / 8 == slot ? value : (i / 8 * 37 + 57) % 256;
                unsigned bit = (octet >> (7 - i % 8)) & 1;
                mask = decision_push(mask, bit);
                ref[i] = bit ? 'D' : 'A';
            }
            for (unsigned pad = 0; pad < 8; ++pad) {
                _Alignas(8) char got[88], expected[88];
                memset(got, '#', sizeof(got));
                memcpy(expected, got, sizeof(expected));
                memcpy(expected + 10 + pad, ref, sizeof(ref));
                decision_line(got + 10 + pad, mask);
                assert(!memcmp(expected, got, sizeof(got)));
            }
        }
    puts("PASS 2048 decision masks at all eight byte alignments with guards");
}
