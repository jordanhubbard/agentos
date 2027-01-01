// SPDX-License-Identifier: BSD-2-Clause
#pragma once
// Private release lab only. After boot output, wait for this delimiter
// before using the existing fixed-size arm_port.h request/reply protocol.
// The operator must keep RX silent until then. Reboot on any framing loss.
#define PRIMARY_READY "\r\nAOS-PORT-1\r\n"
