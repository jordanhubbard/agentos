// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "queue.h"

// One private directory per deterministic job. The coordinator holds
// the directory lock for its lifetime. All errors terminate the run.
struct member_roster {
  unsigned char coordinator[32];
  unsigned char workers[POOL_NODES][32];
  // Generated once at enrollment and included in the map profile.
  unsigned char job_id[32];
};
// On entry only the local coordinator fingerprint is set. True means
// all worker identities were recovered before opening the listener.
struct crl_revision {
  uint64_t number;
  unsigned char hash[32];
};
bool checkpoint_open(const char *path, struct member_roster *roster,
                     const struct crl_revision *revision);
void checkpoint_advance(const struct crl_revision *revision);
void checkpoint_enroll(struct member_roster *roster);
void checkpoint_restore(struct work_queue *q, uint32_t stage, uint32_t count,
                        const uint32_t *input, uint32_t *output,
                        const void *profile, size_t profile_bytes,
                        void (*authorize)(void));
void checkpoint_save(const uint32_t *header, const uint32_t *output);
