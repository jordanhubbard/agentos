// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "queue.h"

// One private directory per deterministic job. The coordinator holds
// the directory lock for its lifetime. All errors terminate the run.
void checkpoint_open(const char *path);
void checkpoint_restore(struct work_queue *q, uint32_t stage, uint32_t count,
                        const uint32_t *input, uint32_t *output,
                        const void *profile, size_t profile_bytes);
void checkpoint_save(const uint32_t *header, const uint32_t *output);
