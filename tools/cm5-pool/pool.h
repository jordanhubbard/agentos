// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <stdint.h>

// Application entry, called once. The runtime supplies pool_map.
int pool_main(void);
// Pure CPU stage linked into the same executable on each worker.
// Do not depend on globals initialized by pool_main or call pool_map here.
uint32_t pool_transform(uint32_t value, uint32_t index);
// Required only when provisioning a compute shader. In a disposable
// worker before admission, supply a valid shader input and return the
// expected output for each lane 0..65534. The first 4 and 5 lanes must
// also be valid as independent tiles. No pool_main state is available.
uint32_t pool_shader_probe(uint32_t lane, uint32_t *word);

// Ordered synchronous map. Input may be NULL for index-generated work.
// Select CPU alone or CPU then the operator-provisioned compute kernel.
// Keep input immutable and disjoint from output until pool_map returns.
// Separate arrays, 24..393210 words. A signaled tile may be retried once
// on another worker. Both stages must be deterministic and side-effect free.
// MPI, TLS and the standalone native stencil stage a full map before copying verified output.
// Give the caller exclusive access until return. The copy is not atomic.
enum pool_stage { CPU_ONLY, CPU_THEN_COMPUTE };
#if defined(CM5_FLEET_SCOPE) || (defined(CM5_GATEWAY) && !defined(CM5_GATEWAY_DIAGNOSTIC))
#define CM5_WORKLOAD_LIMITS
// The linked application defines the finite work authorized per session.
// Map numbers start at one. Zero count denies a map, including policy.
struct pool_profile {
  uint32_t count;
  enum pool_stage stage;
  uint32_t has_input;
};
struct pool_profile pool_profile(uint32_t map);
// Reconstruct the authorized input without trusting previous assignments.
int pool_input_valid(uint32_t map, uint32_t offset, const uint32_t *words,
                     uint32_t count);
#endif
// Hosted coordinator callback. Validate the complete candidate tile against
// the original map input (possibly NULL) or trusted reference state.
// Return nonzero to accept. Do not retain the borrowed tile pointer.
int pool_verify(enum pool_stage stage, const uint32_t *input, uint32_t offset,
                const uint32_t *tile, uint32_t count);
void pool_map(enum pool_stage stage, const uint32_t *input, uint32_t *output,
              uint32_t count);
