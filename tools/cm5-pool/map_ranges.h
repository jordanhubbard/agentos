// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <stdbool.h>
#include <stdint.h>

// Flat virtual addresses. Callers must separately enforce the workload
// length and ensure there are no aliases through other mappings.
static inline bool pool_ranges_valid(const uint32_t *input, uint32_t *output,
                                     uint32_t count) {
  if (!output || !count || UINTPTR_MAX / count < sizeof(*output))
    return false;
  uintptr_t bytes = (uintptr_t)count * sizeof(*output);
  uintptr_t src = (uintptr_t)input, dst = (uintptr_t)output;
  if (dst > UINTPTR_MAX - (bytes - 1))
    return false;
  if (!input)
    return true;
  if (src > UINTPTR_MAX - (bytes - 1))
    return false;
  return (src < dst ? dst - src : src - dst) >= bytes;
}
