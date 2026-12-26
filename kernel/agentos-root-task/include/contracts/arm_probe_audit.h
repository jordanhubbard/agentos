// SPDX-License-Identifier: BSD-2-Clause
#ifndef AGENTOS_ARM_PROBE_AUDIT_H
#define AGENTOS_ARM_PROBE_AUDIT_H

// Microkit ARM probe only. Request AUDIT_READ(sequence), one-based.
// ACK returns sequence, newest, overwritten, actor, operation, outcome.
// DENIED has no words. Reading never advances or frees an entry.
enum { SAMPLE = 1, ACK, DENIED, RETRY, RETIRE, CLAIM, SWAP,
       AUDIT_READ, FAULT_STOP, CPU_STOP, COUNT = 128 };
enum { AUDIT_CHANNEL = 2, AUDIT_DEPTH = 16, AUDIT_WORDS = 6 };
enum { ACTOR_WORKER = 1, ACTOR_SUCCESSOR, ACTOR_READER, ACTOR_WRITER, ACTOR_SPINNER };
typedef struct {
    unsigned actor;
    unsigned operation;
    unsigned outcome;
} arm_probe_event_t;
#endif
