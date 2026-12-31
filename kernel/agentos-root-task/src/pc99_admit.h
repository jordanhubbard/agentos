// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include "contracts/pc99_admit.h"

// Before the first client TCB is started. No delegated port capability.
// The normal debug input helper hides syscall errors, so check both reads.
static bool pc99_admit(void)
{
    if (!g_x86_com1_cap) return false;
    seL4_Word tick = pc99_ticks();
    if (!tick) return false;
    dbg_puts("[rt] PC99 admission challenge=");
    dbg_hex(tick);
    dbg_puts("\n");
    unsigned used = 0;
    while (pc99_ticks() - tick < PC99_ADMIT_TICKS) {
        seL4_X86_IOPort_In8_t status = seL4_X86_IOPort_In8(g_x86_com1_cap, X86_COM1_PORT + 5);
        if (status.error || (status.result & 0x9eu)) return false;
        if (!(status.result & 1u)) continue;
        seL4_X86_IOPort_In8_t data = seL4_X86_IOPort_In8(g_x86_com1_cap, X86_COM1_PORT);
        if (data.error || data.result != pc99_admit_byte(tick, used)) return false;
        if (++used == PC99_ADMIT_BYTES) return pc99_ticks() - tick < PC99_ADMIT_TICKS;
    }
    dbg_puts("[rt] PC99 admission expired\n");
    return false;
}

static __attribute__((noreturn)) void pc99_park(void)
{
    for (;;) (void)seL4_TCB_Suspend(seL4_CapInitThreadTCB);
}
