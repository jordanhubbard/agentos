// SPDX-License-Identifier: BSD-2-Clause
#include "decisions.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void check(uint64_t mask) {
  unsigned char observed[80], reference[80];
  memset(observed, 0xa5, sizeof observed);
  memset(reference, 0xa5, sizeof reference);
  uint64_t history = 0;
  for (unsigned j = 0; j < 64; j++) {
    unsigned deny = (mask >> j) & 1;
    reference[10 + j] = deny ? 'D' : 'A';
    history = record_decision(history, deny);
  }
  assert(history == mask);
  expand_decisions((char *)observed + 10, history);
  assert(!memcmp(observed, reference, sizeof observed));
}

int main(void) {
  for (unsigned lane = 0; lane < 8; lane++)
    for (uint64_t byte = 0; byte < 256; byte++) {
      uint64_t bits = byte << (lane * 8);
      check(bits);
      check(~bits);
    }
  for (unsigned gen = 1; gen <= 100; gen++) {
    uint64_t mask = 0;
    for (unsigned j = 0; j < 64; j++)
      if ((j + gen) % 16 == 0)
        mask |= UINT64_C(1) << j;
    check(mask);
  }
  puts("PASS 4196 complete decision sequences with guards");
}
