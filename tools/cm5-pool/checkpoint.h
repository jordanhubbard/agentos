// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "queue.h"

// One private directory per deterministic job. The coordinator holds
// the directory lock and a per-job Linux network namespace claim for
// its lifetime. All errors terminate the run.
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
// The canonical text is also the external selector for a pinned restart.
#define JOB_TEXT_SIZE (2 * sizeof(((struct member_roster *)0)->job_id) + 1)
void checkpoint_id(char text[JOB_TEXT_SIZE], const struct member_roster *roster);
// CM5_CHECKPOINT_JOB=new requires enrollment. Any other supplied value
// requires an existing matching roster before even a CRL update.
// CM5_CRL_STATE selects a separate locked policy directory for signed
// jobs. Retain it independently when restoring the checkpoint directory.
// CM5_CRL_SYNC selects a distinct v3 roster for each signed job mode.
// CM5_FINISH_ACK additionally requires synchronization and v4 enrollment.
// Protocol changes require fresh enrollment, never an in-place restart.
bool checkpoint_open(const char *path, struct member_roster *roster,
                     const struct crl_revision *revision);
// Consume a preauthorized epoch after validating recovery, before listen.
// A coordinator grant ending in " crl\n" also compares the verified
// startup DER digest in the same transaction. Never retry as unbound.
void checkpoint_start(bool restored);
// Check the persistent worker's enrollment and consume its one-use start
// before probing hardware or connecting to a coordinator.
// Return the immutable coordinator DER fingerprint for v2/v3, NULL for v1.
// Scoped grants ending in " lists\n" compare both verified DER snapshots,
// operator first and previously delivered second, before spending the epoch.
const char *worker_start(int state, const char *path, const unsigned char leaf[32],
                         const struct crl_revision *local,
                         const struct crl_revision *received);
#if defined(CM5_GATEWAY) || defined(CM5_FLEET_SCOPE)
// Quorum scope is 64 job hex bytes followed by 32 epoch hex
// bytes. Read only after successful one-use admission in this process.
#define LAUNCH_SCOPE_BYTES 96
bool launch_scope(unsigned char scope[LAUNCH_SCOPE_BYTES]);
#endif
// Failure is terminal. The in-memory revision may be ahead of disk.
bool checkpoint_advance(const struct crl_revision *revision);
// A failed ownership claim, policy or roster write terminates the session.
bool checkpoint_enroll(struct member_roster *roster);
// staged is caller-owned private scratch for count words. Publish only
// after filling missing ranges and checking the roster again.
// False means a record was unreadable or invalid. Discard the entire
// private stage and terminate all sessions before reporting failure.
bool checkpoint_restore(struct work_queue *q, uint32_t stage, uint32_t count,
                        const uint32_t *input, uint32_t *staged,
                        const void *profile, size_t profile_bytes,
                        void (*authorize)(void));
// Zero on success or when disabled. On storage failure return errno.
// Terminate before credit. A directory sync failure can follow a visible link.
int checkpoint_save(const uint32_t *header, const uint32_t *output);
