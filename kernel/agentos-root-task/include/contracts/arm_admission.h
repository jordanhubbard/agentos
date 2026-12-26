// SPDX-License-Identifier: BSD-2-Clause
#pragma once
// Local Microkit admission. Only channel zero may command or inspect.
// START/STOP(child, epoch) -> GRANTED or REFUSED without words.
// STATUS() -> GRANTED(active, next_epoch, retired_mask, first_progress,
//                     second_progress, first_denials, second_denials).
// Each child is single-use. There is no external token or reboot epoch.
// Each private passive service accepts REPLACE(word) -> GRANTED(previous).
// Other labels and malformed lengths return REFUSED without words.
enum { START = 1, STOP, STATUS, GRANTED, REFUSED, REPLACE, STATUS_WORDS = 7 };
enum { FLOOD_MIN = 4096 };
enum { CONTROL = 0, FIRST = 1, SECOND = 2 };
