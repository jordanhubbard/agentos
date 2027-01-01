// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <inttypes.h>

enum { SEGMENT = 1 << 20 };
#define CAPTURE_PREFIX "{\"rotations\":"
#define CAPTURE_FORMAT CAPTURE_PREFIX "%" PRIu64 ",\"target_start\":%" PRIu64 \
                       ",\"discarded_bytes\":%" PRIu64 "}"
#define CAPTURE_SOCKET "/run/collector.sock"
#define USB_SESSION "/run/console.id"
