// Signed PC99 survivor. The peer deliberately faults at this same VA.
#include "agentos.h"
#include "sel4_ipc.h"
#include "system_desc.h"
#include "contracts/entropy_contract.h"
#include "contracts/pc99_ipc.h"

static bool call_service(seL4_Word challenge, unsigned round)
{
    sel4_msg_t req = { .opcode = MSG_ENTROPY_GET, .length = sizeof(aos_entropy_req_t) };
    bool valid = ((challenge >> round) & 1u) != 0;
    rep_u32(&req, 0, valid ? AOS_ENTROPY_VERSION : 0);
    rep_u32(&req, 4, round + 1);
    rep_u32(&req, 8, 0);
    _sel4_msg_to_mrs(&req);
    seL4_MessageInfo_t reply = seL4_Call(PD_CNODE_SLOT_ENTROPY_PD_EP,
        seL4_MessageInfo_new(MSG_ENTROPY_GET, 0, 0, _SEL4_MR_COUNT));
    return seL4_MessageInfo_get_length(reply) == _SEL4_MR_COUNT &&
        !seL4_MessageInfo_get_label(reply) && !seL4_MessageInfo_get_extraCaps(reply) &&
        !seL4_GetMR(0) && seL4_GetMR(1) == 8 &&
        seL4_GetMR(2) == (valid ? AOS_ENTROPY_ERR_UNAVAILABLE : AOS_ENTROPY_ERR_VERSION);
}

static void respond(seL4_MessageInfo_t reply)
{
    volatile seL4_Word *page = (volatile seL4_Word *)PC99_FAULT_ADDRESS;
    seL4_Word challenge = seL4_GetMR(0);
    unsigned n = 0;
#ifdef AGENTOS_PC99_RECYCLE
    const seL4_CPtr denied[] = {PC99_STALE_SLOT, PD_CNODE_SLOT_LOG_DRAIN_EP};
    for (unsigned i = 0; i < sizeof(denied) / sizeof(denied[0]); i++) {
        seL4_MessageInfo_t result = seL4_Call(denied[i], seL4_MessageInfo_new(0, 0, 0, 0));
        if (seL4_MessageInfo_get_label(result) != seL4_InvalidCapability ||
            seL4_MessageInfo_get_length(result) != 1 || seL4_MessageInfo_get_extraCaps(result) ||
            seL4_GetMR(0)) challenge = 0;
    }
#endif
    if (seL4_MessageInfo_get_length(reply) == 1 && !seL4_MessageInfo_get_label(reply) &&
        !seL4_MessageInfo_get_extraCaps(reply) && challenge) {
        while (n < PC99_ROUNDS && call_service(challenge, n)) ++n;
    }
    for (unsigned i = 0; i < PC99_PAGE_WORDS; ++i)
        if (page[i] != PC99_SENTINEL(i)) n = 0;
    seL4_SetMR(0, challenge);
    seL4_SetMR(1, n);
}

void pd_main(seL4_CPtr self, seL4_CPtr ns)
{
    volatile seL4_Word *page = (volatile seL4_Word *)PC99_FAULT_ADDRESS;
    for (unsigned i = 0; i < PC99_PAGE_WORDS; ++i) page[i] = PC99_SENTINEL(i);
    respond(seL4_Call(PC99_REPORT_SLOT, seL4_MessageInfo_new(PC99_READY_LABEL, 0, 0, 0)));
#ifdef AGENTOS_PC99_RECYCLE
    for (unsigned i = 1; i < PC99_GENERATIONS; ++i)
#endif
        respond(seL4_Call(PC99_REPORT_SLOT, seL4_MessageInfo_new(PC99_PROGRESS_LABEL, 0, 0, 2)));
    seL4_Send(PC99_REPORT_SLOT, seL4_MessageInfo_new(PC99_DONE_LABEL, 0, 0, 2));
#ifdef AGENTOS_PC99_RECYCLE
    extern const unsigned char pc99_in[];
    seL4_SetMR(0, (seL4_Word)pc99_in);
    seL4_Send(PC99_REPORT_SLOT, seL4_MessageInfo_new(PC99_IO_LABEL, 0, 0, 1));
    __asm__ volatile(".global pc99_in\npc99_in: inb %%dx, %%al\nud2"
                     : : "d"(PC99_SCRATCH_PORT) : "rax", "memory");
#endif
    for (;;) seL4_Yield();
}
