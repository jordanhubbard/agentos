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
  WORK_FD = 3,
  // Only hardware-profile children inherit the supervisor's board claim.
  CLAIM_FD = 4
};
enum { MAP, OFFSET, LENGTH, ATTEMPT, HEADER_WORDS };
static inline int tile_range_valid(uint32_t offset, uint32_t n) {
  return n >= POOL_CORES && n <= POOL_MAX_CHUNK &&
         offset <= POOL_NODES * POOL_MAX_CHUNK - n;
}
// Completion word after the header. Only zero carries result words.
// 1 is a rejected computation. 129..255 encode signals. A clean exit
// first observed after expiry is distinct from death by signal.
enum { TILE_LATE = 256 };
static inline int tile_retryable(uint32_t status) {
  return (status > 128 && status < 256) || status == TILE_LATE;
}
// Local continuity check only. Never use driver-reported IDs for membership.
struct pool_device {
  uint8_t device[16], driver[16];
  uint32_t vendor, model, version, api;
};
// The supervisor keeps its mapping through reap. Freeze the extent and
// seal set before sharing the fd, while allowing writes to the result.
#define WORK_PAGE_SEALS (F_SEAL_GROW | F_SEAL_SHRINK | F_SEAL_SEAL)
struct work_page {
  uint32_t supervisor;
  uint32_t header[HEADER_WORDS];
  uint32_t stage, mode, shader_bytes, probe;
  struct pool_device device;
  // Linux SO_COOKIE identifies the inherited socket across exec.
  // The supervisor retains a private copy. Software launches use zero.
  uint64_t board_cookie;
  // Fresh zero-filled memfd per launch. Only compute_tile publishes this
  // after all callbacks, dispatches and probe checks return successfully.
  uint32_t completed;
  uint32_t shader[16384];
  uint32_t data[POOL_MAX_CHUNK];
};
_Static_assert(__atomic_always_lock_free(sizeof(uint32_t), 0),
               "work page completion must be process shared");
int compute_tile(void);
// One trusted supervisor per job. Hardware readiness takes an exclusive
// claim in this Linux network namespace until the last holder exits.
// Only the acquiring supervisor may reuse it. A fork inherits a reference
// but cannot probe or launch hardware work using that reference.
int worker_ready(enum pool_mode mode, const uint32_t *shader,
                 uint32_t shader_bytes);

#include <sys/types.h>
struct child {
  pid_t pid;
  int pidfd;
  int64_t started_ms, deadline_ms;
  struct work_page *page;
  // Private until the final collect. A pending WNOHANG keeps ownership.
  unsigned char *request;
  uint32_t program_bytes;
  // Private launch authority. Zero generation means no prior probe required.
  uint64_t generation;
  int hardware;
};
struct child start_tile(const uint32_t *header, uint32_t stage,
                        const uint32_t *input, enum pool_mode mode,
                        const uint32_t *shader, uint32_t shader_bytes);
// The TLS worker's local absolute CLOCK_MONOTONIC deadline, never a
// timestamp received from the coordinator.
struct child start_tile_until(const uint32_t *header, uint32_t stage,
                              const uint32_t *input, enum pool_mode mode,
                              const uint32_t *shader, uint32_t shader_bytes,
                              int64_t until);
int collect_tile(struct child child, int flags);
