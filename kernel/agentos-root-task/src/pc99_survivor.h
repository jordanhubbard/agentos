#pragma once
/* The root's own cap to this page never enters either client CSpace.
 * The survivor gets a mapping, the offender gets neither. */
typedef struct {
    seL4_CPtr endpoint, reply, tcb, cnode, frame, observer;
    unsigned depth;
    seL4_Word first_tick, consumed;
} pc99_survivor_t;

static bool pc99_prepare(pc99_survivor_t *p, seL4_CPtr vspace)
{
    p->endpoint = ep_alloc();
    p->observer = ut_alloc_slot();
    return p->endpoint && p->observer &&
        ut_alloc_cap(seL4_ReplyObject, 0, &p->reply) == seL4_NoError &&
        ut_alloc_cap(seL4_ARM_SmallPageObject, 0, &p->frame) == seL4_NoError &&
        seL4_CNode_Copy(seL4_CapInitThreadCNode, p->observer, 64u,
            seL4_CapInitThreadCNode, p->frame, 64u,
            seL4_CapRights_new(0, 0, 1, 0)) == seL4_NoError &&
        pd_vspace_map_device_frame(vspace, p->frame, PC99_FAULT_ADDRESS) == seL4_NoError &&
        seL4_CNode_Mint(p->cnode, PC99_REPORT_SLOT, p->depth, seL4_CapInitThreadCNode,
            p->endpoint, 64u, seL4_CapRights_new(1, 0, 0, 1),
            PC99_SURVIVOR_BADGE) == seL4_NoError;
}

static bool pc99_intact(const pc99_survivor_t *p)
{
    _Static_assert(PC99_PAGE_WORDS * sizeof(seL4_Word) == 4096u, "expected one page");
    if (pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, p->observer,
                                   RT_VQ_SCRATCH_VA) != seL4_NoError) return false;
    const volatile seL4_Word *page = (const volatile seL4_Word *)RT_VQ_SCRATCH_VA;
    bool ok = true;
    for (unsigned i = 0; i < PC99_PAGE_WORDS; ++i)
        if (page[i] != PC99_SENTINEL(i)) ok = false;
    return seL4_ARCH_Page_Unmap(p->observer) == seL4_NoError && ok;
}

static bool pc99_ready(const pc99_survivor_t *p)
{
    if (!p->endpoint) return false;
    seL4_Word badge = 0;
    seL4_MessageInfo_t msg = seL4_Recv(p->endpoint, &badge, p->reply);
    return badge == PC99_SURVIVOR_BADGE && seL4_MessageInfo_get_label(msg) == PC99_READY_LABEL &&
        !seL4_MessageInfo_get_length(msg) && !seL4_MessageInfo_get_extraCaps(msg) &&
        pc99_intact(p);
}

/* This is a local progress measurement, never a source of secrets. */
static seL4_Word pc99_ticks(void)
{
    uint32_t lo, hi;
    __asm__ volatile("lfence; rdtsc; lfence" : "=a"(lo), "=d"(hi) :: "memory");
    return ((seL4_Word)hi << 32) | lo;
}

static bool pc99_response(seL4_MessageInfo_t msg, seL4_Word badge,
                          seL4_Word label, seL4_Word challenge)
{
    return badge == PC99_SURVIVOR_BADGE &&
        seL4_MessageInfo_get_label(msg) == label &&
        seL4_MessageInfo_get_length(msg) == 2 && !seL4_MessageInfo_get_extraCaps(msg) &&
        seL4_GetMR(0) == challenge && seL4_GetMR(1) == PC99_ROUNDS;
}

#ifndef AGENTOS_PC99_RECYCLE
static bool pc99_progress(pc99_survivor_t *p)
{
    /* Consumed returns microseconds since the previous sample. Discard
     * startup and IPC work before releasing the lower-priority client. */
    const seL4_CPtr sc = PD_SLOT_SC(PC99_CLIENT_INDEX);
    if (seL4_SchedContext_Consumed(sc).error != seL4_NoError) return false;
    seL4_Word badge = 0;
    p->first_tick = pc99_ticks();
    seL4_SetMR(0, p->first_tick);
    seL4_Send(p->reply, seL4_MessageInfo_new(0, 0, 0, 1));
    seL4_MessageInfo_t msg = seL4_Recv(p->endpoint, &badge, p->reply);
    if (!pc99_response(msg, badge, PC99_PROGRESS_LABEL, p->first_tick)) return false;
    seL4_SchedContext_Consumed_t sample = seL4_SchedContext_Consumed(sc);
    if (sample.error) return false;
    p->consumed = sample.consumed;
    dbg_puts("[rt] PC99 pressure first_us=");
    dbg_hex(p->consumed);
    dbg_puts("\n");
    return p->consumed && pc99_intact(p) &&
        pc99_ticks() - p->first_tick < PC99_TICK_LIMIT;
}

static bool pc99_challenge(const pc99_survivor_t *p)
{
    seL4_SchedContext_Consumed_t sample = seL4_SchedContext_Consumed(PD_SLOT_SC(PC99_CLIENT_INDEX));
    if (sample.error) return false;
    dbg_puts("[rt] PC99 pressure remaining_us=");
    dbg_hex(sample.consumed);
    dbg_puts("\n");
    if (!sample.consumed || sample.consumed + p->consumed <= PC99_BUDGET_US) return false;
    if (!pc99_intact(p)) return false;
    seL4_Word start = pc99_ticks(), badge = 0;
    if (!start || start <= p->first_tick) return false;
    seL4_SetMR(0, start);
    seL4_Send(p->reply, seL4_MessageInfo_new(0, 0, 0, 1));
    seL4_MessageInfo_t msg = seL4_Wait(p->endpoint, &badge);
    bool valid = pc99_response(msg, badge, PC99_DONE_LABEL, start);
    if (seL4_TCB_Suspend(p->tcb) != seL4_NoError ||
        seL4_CNode_Delete(p->cnode, PD_CNODE_SLOT_ENTROPY_PD_EP, p->depth) != seL4_NoError ||
        seL4_CNode_Delete(p->cnode, PC99_REPORT_SLOT, p->depth) != seL4_NoError ||
        !pc99_intact(p) || seL4_ARCH_Page_Unmap(p->frame) != seL4_NoError) return false;
    seL4_Word elapsed = pc99_ticks() - start;
    dbg_puts("[rt] PC99 survivor ticks=");
    dbg_hex(elapsed);
    dbg_puts("\n");
    return valid && elapsed && elapsed < PC99_TICK_LIMIT;
}
#endif
