// SPDX-License-Identifier: BSD-2-Clause
#pragma once
// Local Microkit admission. Only channel zero may command or inspect.
// START/STOP(child, epoch) -> GRANTED or REFUSED without words.
// STATUS() -> GRANTED(active, next_epoch, retired_mask, refused_mask,
//                     first_progress, second_progress).
// Each child is single-use. There is no external token or reboot epoch.
enum { START = 1, STOP, STATUS, GRANTED, REFUSED, STATUS_WORDS = 6 };
enum { CONTROL = 0, FIRST = 1, SECOND = 2 };
