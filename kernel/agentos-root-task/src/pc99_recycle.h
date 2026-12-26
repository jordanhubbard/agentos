#pragma once
/* Disposable signed PC99 test only. No tenant receives the reserve cap.
 * Only the fault badge derives from an external object in the dynamic
 * slot range. Delete it explicitly before reusing that range. */
#define PC99_RESERVE_BITS 21u
typedef struct {
    seL4_CPtr pool, probe, page, observer, fault, ack;
    seL4_Word physical;
    unsigned generation;
} pc99_cycle_t;

static bool pc99_begin(pc99_cycle_t *c)
{
    if (!c->generation) {
        c->probe = ut_alloc_slot();
        if (!c->probe || ut_alloc_cap(seL4_UntypedObject, PC99_RESERVE_BITS, &c->pool) ||
            ut_alloc_cap(seL4_ReplyObject, 0, &c->ack)) return false;
    }
    if (!ut_client_begin(c->pool) ||
        ut_alloc_cap(seL4_ARM_SmallPageObject, 0, &c->page)) return false;
    /* Identical size and destination to the post-revoke probe. This must
     * fail even when general RAM is plentiful. */
    if (ut_alloc(seL4_UntypedObject, PC99_RESERVE_BITS, seL4_CapInitThreadCNode,
                 c->probe, 64) != seL4_NotEnoughMemory) {
        dbg_puts("[rt] PC99 service report rejected: reserve\n");
        return false;
    }
    seL4_X86_Page_GetAddress_t addr = seL4_X86_Page_GetAddress(c->page);
    if (addr.error || (c->generation && addr.paddr != c->physical)) return false;
    c->physical = addr.paddr;
    c->observer = ut_alloc_slot();
    return c->observer &&
        !seL4_CNode_Copy(seL4_CapInitThreadCNode, c->observer, 64,
            seL4_CapInitThreadCNode, c->page, 64, seL4_CapRights_new(0, 0, 1, 0));
}

static bool pc99_page_check(pc99_cycle_t *c, bool dirty)
{
    if (pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, c->observer,
                                    RT_VQ_SCRATCH_VA)) return false;
    const volatile seL4_Word *words = (const volatile seL4_Word *)RT_VQ_SCRATCH_VA;
    bool ok = true;
    for (unsigned i = 0; i < PC99_PAGE_WORDS; i++)
        if (words[i] != (dirty ? PC99_SENTINEL(i) : 0)) ok = false;
    return !seL4_ARCH_Page_Unmap(c->observer) && ok;
}

/* Root keeps receive authority. Only the survivor TCB gets this fault
 * endpoint, so an ordinary IPC message cannot substitute for a trap. */
static bool pc99_port_denied(pc99_survivor_t *p, seL4_CPtr io_fault)
{
    seL4_Word badge = 0;
    seL4_MessageInfo_t msg = seL4_Wait(p->endpoint, &badge);
    if (badge != PC99_SURVIVOR_BADGE || seL4_MessageInfo_get_label(msg) != PC99_IO_LABEL ||
        seL4_MessageInfo_get_length(msg) != 1 || seL4_MessageInfo_get_extraCaps(msg)) return false;
    seL4_Word ip = seL4_GetMR(0);
    msg = seL4_Wait(io_fault, &badge);
    if (badge || seL4_MessageInfo_get_label(msg) != seL4_Fault_UserException ||
        seL4_MessageInfo_get_length(msg) != seL4_UserException_Length ||
        seL4_MessageInfo_get_extraCaps(msg) || !ip ||
        seL4_GetMR(seL4_UserException_FaultIP) != ip ||
        seL4_GetMR(seL4_UserException_Number) != 13 ||
        seL4_GetMR(seL4_UserException_Code) != 0) return false;
    seL4_UserContext regs;
    if (seL4_TCB_ReadRegisters(p->tcb, true, 0, sizeof(regs) / sizeof(seL4_Word), &regs) ||
        (regs.rdx & 0xffffu) != PC99_SCRATCH_PORT) return false;
    dbg_puts("[rt] PC99 IN 0x3ff denied GP at ");
    dbg_hex(ip);
    dbg_puts("\n");
    return true;
}

static bool pc99_recycle(pc99_cycle_t *c, pc99_survivor_t *p, seL4_CPtr report,
                         seL4_Word priority)
{
    /* A live alias outside the retired CSpace forces revocation to cross
     * a domain boundary. It is minted only after the reporter stops. */
    const seL4_CPtr root = seL4_CapInitThreadCNode;
    if (!pc99_page_check(c, true) ||
        seL4_CNode_Mint(p->cnode, PC99_STALE_SLOT, p->depth, root, report, 64,
            seL4_CapRights_new(1, 0, 0, 1), PC99_STALE_BADGE) ||
        seL4_CNode_Delete(root, c->fault, 64) ||
        seL4_CNode_Revoke(root, c->pool, 64)) return false;

    /* A child the full size of its parent cannot fit alongside even one
     * live allocation. Also probe the old TCB slot before repopulating. */
    if (seL4_Untyped_Retype(c->pool, seL4_UntypedObject, PC99_RESERVE_BITS,
                            root, 0, 0, c->probe, 1) ||
        seL4_CNode_Delete(root, c->probe, 64) ||
        !ut_client_slots_empty(c->probe)) return false;
    const seL4_CPtr fixed[] = { PD_SLOT_TCB(PC99_CLIENT_INDEX), PD_SLOT_SC(PC99_CLIENT_INDEX),
        PD_SLOT_CNODE(PC99_CLIENT_INDEX), PD_SLOT_IPC_FRAME(PC99_CLIENT_INDEX) };
    for (unsigned i = 0; i < sizeof(fixed) / sizeof(fixed[0]); ++i)
        if (seL4_CNode_Copy(root, c->probe, 64, root, fixed[i], 64,
                            seL4_AllRights) != seL4_FailedLookup) return false;

    const bool last = c->generation + 1 == PC99_GENERATIONS;
    seL4_CPtr io_fault = seL4_CapNull;
    if (last && (ut_alloc_cap(seL4_EndpointObject, 0, &io_fault) ||
        seL4_TCB_SetSchedParams(p->tcb, seL4_CapInitThreadTCB, 255, priority,
            PD_SLOT_SC(PC99_SURVIVOR_INDEX), io_fault))) return false;
    seL4_Word start = pc99_ticks(), badge = 0;
    seL4_SetMR(0, start);
    seL4_Send(p->reply, seL4_MessageInfo_new(0, 0, 0, 1));
    seL4_MessageInfo_t msg = last ? seL4_Wait(p->endpoint, &badge)
                                  : seL4_Recv(p->endpoint, &badge, p->reply);
    if (!pc99_response(msg, badge, last ? PC99_DONE_LABEL : PC99_PROGRESS_LABEL, start) ||
        !pc99_intact(p)) return false;
    seL4_Word elapsed = pc99_ticks() - start;
    if (!elapsed || elapsed >= PC99_TICK_LIMIT) return false;
    if (last && (!pc99_port_denied(p, io_fault) ||
        seL4_CNode_Delete(p->cnode, PD_CNODE_SLOT_ENTROPY_PD_EP, p->depth) ||
        seL4_CNode_Delete(p->cnode, PC99_REPORT_SLOT, p->depth) ||
        seL4_ARCH_Page_Unmap(p->frame))) return false;
    dbg_puts("[rt] PC99 reclaimed stale and log denied calls=32 ticks=");
    dbg_hex(elapsed);
    dbg_puts("\n");
    return true;
}
