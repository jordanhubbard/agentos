/* Single-vCPU TCG lab only. The VMM never uses SIMD in its own context.
 * Borrow the guest's first 1 KiB while the guest SC is detached. Only
 * the fixed EL1 instruction stream below runs while it is replaced. */
#pragma once
#define FP_PAIRS(op) \
    op " q0,q1,[x0],#32\n" op " q2,q3,[x0],#32\n" \
    op " q4,q5,[x0],#32\n" op " q6,q7,[x0],#32\n" \
    op " q8,q9,[x0],#32\n" op " q10,q11,[x0],#32\n" \
    op " q12,q13,[x0],#32\n" op " q14,q15,[x0],#32\n" \
    op " q16,q17,[x0],#32\n" op " q18,q19,[x0],#32\n" \
    op " q20,q21,[x0],#32\n" op " q22,q23,[x0],#32\n" \
    op " q24,q25,[x0],#32\n" op " q26,q27,[x0],#32\n" \
    op " q28,q29,[x0],#32\n" op " q30,q31,[x0],#32\n"
__asm__(".pushsection .rodata\n.balign 4\n.arch_extension fp\n"
        "fp_stub:\ncbz x1, 1f\n" FP_PAIRS("ldp")
        "ldp x3,x4,[x0]\nmsr fpcr,x3\nmsr fpsr,x4\nb 2f\n"
        "1:\n" FP_PAIRS("stp")
        "mrs x3,fpcr\nmrs x4,fpsr\nstp x3,x4,[x0]\n"
        "2: mov w5,#1\nstlr w5,[x2]\n"
        "fp_stop: b fp_stop\n.popsection\n");
#undef FP_PAIRS
extern const unsigned char fp_stub[], fp_stop[];

static bool guest_fp_eligible(const guest_export_t *state)
{
#ifdef AGENTOS_GUEST_EL0_TEST
    /* AArch64 EL0t only. Never enter the routine on a kernel cut. */
    if ((state->user.spsr & 31) || (state->user.pc & 3)) return false;
#else
    /* Only the three aligned instructions in tests/guest/arm_fp.S. */
    if ((state->user.spsr & 31) || (state->user.pc & 3) ||
        state->user.pc < 0x410100 || state->user.pc > 0x410108) return false;
#endif
    for (unsigned i = 0; i < 4; i++) if (state->list[i]) return false;
    return true;
}

static bool guest_fp_transfer(guest_export_t *state, bool load, bool suspended)
{
    static unsigned char backup[1024];
    const uintptr_t base = g_guest_profile->guest_gpa_base;
    unsigned char *ram = (void *)guest_ram_vaddr;
    uint32_t *done = (void *)(ram + 240);
    const size_t size = (uintptr_t)fp_stop + 4 - (uintptr_t)fp_stub;
    const seL4_CPtr tcb = AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID;
    const seL4_CPtr sc = AOS_GUEST_SC_CAP_BASE + GUEST_BOOT_VCPU_ID;
    const seL4_CPtr cap = vmm_vcpu_cap(GUEST_BOOT_VCPU_ID);
    if (!size || size > 240 || base != 0x40000000 || !guest_fp_eligible(state)) return false;
    __builtin_memcpy(backup, ram, sizeof(backup));
    __builtin_memcpy(ram, fp_stub, size);
    *done = 0;
    if (load) __builtin_memcpy(ram + 256, state->fp, sizeof(state->fp));
    else memset(ram + 256, 0, sizeof(state->fp));
    __asm__ volatile("dsb sy; isb" ::: "memory");
    seL4_UserContext r = {.pc=base, .spsr=0x3c5, .x0=base+256, .x1=load, .x2=base+240};
    /* Mask the virtual timer before rebinding. A due timer can fault
     * before the first EL1 instruction even with DAIF masked. MMU off,
     * little endian. Never issue TCB_Suspend
     * on the source or unmask a pending guest fault. The fresh receiver
     * starts suspended after the GIC probe and needs one resume. */
#ifdef AGENTOS_GUEST_FP_REUSE_TEST
    (void)suspended;
    const bool resume = true; /* both fresh and retired TCBs are suspended */
#else
    const bool resume = load || suspended;
#endif
    if (seL4_ARM_VCPU_WriteRegs(cap, seL4_VCPUReg_CNTV_CTL, 0) ||
        seL4_ARM_VCPU_WriteRegs(cap, seL4_VCPUReg_SCTLR, 0x30d00800) ||
        seL4_ARM_VCPU_WriteRegs(cap, seL4_VCPUReg_CPACR, 3u << 20) ||
        seL4_TCB_WriteRegisters(tcb, resume, 0, SEL4_USER_CONTEXT_SIZE, &r) ||
        seL4_SchedContext_Bind(sc, tcb)) return false;
    uint64_t start, now;
    __asm__ volatile("mrs %0,cntpct_el0" : "=r"(start));
    while (!__atomic_load_n(done, __ATOMIC_ACQUIRE)) {
        seL4_Yield();
        __asm__ volatile("mrs %0,cntpct_el0" : "=r"(now));
        if (now - start > 2 * guest_counter_hz()) break;
    }
    if (seL4_SchedContext_UnbindObject(sc, tcb) ||
        seL4_TCB_ReadRegisters(tcb, false, 0, SEL4_USER_CONTEXT_SIZE, &r)) return false;
    if (*done != 1 || r.pc != base + size - 4) {
        /* Only classify the failure. Guest addresses and data stay private. */
        if (*done != 1) {
            printf("[fp] completion check failed: marker %s, stub %s\n",
                   *done ? "invalid" : "missing", r.pc == base ? "at entry" : "away from entry");
        } else {
            printf("[fp] completion check failed: unexpected stop position\n");
        }
        return false;
    }
#ifdef AGENTOS_GUEST_FP_REUSE_TEST
    if (seL4_TCB_Suspend(tcb)) return false;
#endif
#ifdef AGENTOS_GUEST_IMPORT_TEST
    if (!load && seL4_TCB_Suspend(tcb)) return false;
#endif
    if (!load) __builtin_memcpy(state->fp, ram + 256, sizeof(state->fp));
    __builtin_memcpy(ram, backup, sizeof(backup));
    memset(backup, 0, sizeof(backup));
    __asm__ volatile("dsb sy; isb" ::: "memory");
    return !seL4_ARM_VCPU_WriteRegs(cap, seL4_VCPUReg_SCTLR, state->sys[seL4_VCPUReg_SCTLR]) &&
           !seL4_ARM_VCPU_WriteRegs(cap, seL4_VCPUReg_CNTV_CTL, state->sys[seL4_VCPUReg_CNTV_CTL]) &&
           !seL4_ARM_VCPU_WriteRegs(cap, seL4_VCPUReg_CPACR, state->sys[seL4_VCPUReg_CPACR]) &&
           !seL4_TCB_WriteRegisters(tcb, false, 0, SEL4_USER_CONTEXT_SIZE, &state->user);
}

#ifdef AGENTOS_GUEST_FP_REUSE_TEST
/* The managed diagnostic owns the original guest budget. Only DESTROY
 * may cancel outstanding guest IPC. No guest code runs between the last
 * write and revoking the execution pool. */
static unsigned fp_generation;
static bool fp_retired;
static uint64_t fp_pattern(unsigned n)
{
    if (n == 64) return 0x400000;
    if (n == 65) return 0x8000001;
    return UINT64_C(0xa073000000000000) | ((uint64_t)fp_generation << 16) | n;
}
static bool fp_check_generation(bool retire)
{
    static guest_export_t probe;
    const seL4_CPtr tcb = AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID;
    const seL4_CPtr sc = AOS_GUEST_SC_CAP_BASE + GUEST_BOOT_VCPU_ID;
    if (retire && fp_retired) return true;
    if (retire) {
        if (!fp_generation || seL4_TCB_Suspend(tcb)) return false;
    } else {
        if (seL4_SchedContext_UnbindObject(sc, tcb)) return false;
        fp_generation++;
    }
    memset(&probe, 0, sizeof(probe));
    unsigned regs[] = { seL4_VCPUReg_SCTLR, seL4_VCPUReg_CPACR, seL4_VCPUReg_CNTV_CTL };
    for (unsigned i = 0; i < 3; i++) {
        seL4_ARM_VCPU_ReadRegs_t reg = seL4_ARM_VCPU_ReadRegs(vmm_vcpu_cap(GUEST_BOOT_VCPU_ID), regs[i]);
        if (reg.error) return false;
        probe.sys[regs[i]] = reg.value;
    }
    if (retire) {
        for (unsigned i = 0; i < 66; i++) probe.fp[i] = fp_pattern(i);
        if (!guest_fp_transfer(&probe, true, true)) return false;
    }
    memset(probe.fp, 0xff, sizeof(probe.fp));
    if (!guest_fp_transfer(&probe, false, true)) return false;
    for (unsigned i = 0; i < 66; i++)
        if (probe.fp[i] != (retire ? fp_pattern(i) : 0)) return false;
    memset(&probe, 0, sizeof(probe));
    if (!retire && seL4_SchedContext_Bind(sc, tcb)) return false;
    fp_retired = retire;
    printf("[fp-reuse] generation=%u %s\n", fp_generation, retire ? "dirty" : "zero");
    return true;
}
#endif
