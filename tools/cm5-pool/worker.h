// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <stdint.h>

// Private Linux worker ABI. Only integer headers and words go over MPI.
enum pool_mode { POOL_SOFTWARE, POOL_V3DV };
enum {
  POOL_NODES = 6,
  POOL_CORES = 4,
  POOL_MAX_CHUNK = 65535,
  POOL_TILES = 24,
  WORK_FD = 3
};
enum { MAP, OFFSET, LENGTH, ATTEMPT, HEADER_WORDS };
struct work_page {
  uint32_t supervisor;
  uint32_t header[HEADER_WORDS];
  uint32_t stage, mode, shader_bytes;
  uint32_t shader[16384];
  uint32_t data[POOL_MAX_CHUNK];
};
int compute_tile(void);
