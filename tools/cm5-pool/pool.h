// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <stdint.h>

// Application entry, called once. The runtime supplies pool_map.
int pool_main(void);
// Pure CPU stage linked into the same executable on each worker.
// Do not depend on globals initialized by pool_main or call pool_map here.
uint32_t pool_transform(uint32_t value, uint32_t index);

// Ordered synchronous map. Input may be NULL for index-generated work.
// Select CPU alone or CPU then the operator-provisioned compute kernel.
// Keep input immutable and disjoint from output until pool_map returns.
// Separate arrays, 24..393210 words. A signaled tile may be retried once
// on another worker. Both stages must be deterministic and side-effect free.
enum pool_stage { CPU_ONLY, CPU_THEN_COMPUTE };
// Hosted coordinator callback. Validate the complete candidate tile against
// the original map input (possibly NULL) or trusted reference state.
// Return nonzero to accept. Do not retain the borrowed tile pointer.
int pool_verify(enum pool_stage stage, const uint32_t *input, uint32_t offset,
                const uint32_t *tile, uint32_t count);
void pool_map(enum pool_stage stage, const uint32_t *input, uint32_t *output,
              uint32_t count);
