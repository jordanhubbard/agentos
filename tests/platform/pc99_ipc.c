// PC99 device-free service exercise. Only root can paint the display.
#include "agentos.h"
#include "sel4_ipc.h"
#include "system_desc.h"
#include "contracts/entropy_contract.h"
#include "contracts/pc99_ipc.h"

static seL4_MessageInfo_t request(uint32_t version, uint32_t size, uint32_t reserved)
{
    sel4_msg_t req = { .opcode = MSG_ENTROPY_GET, .length = sizeof(aos_entropy_req_t) };
    rep_u32(&req, 0, version);
    rep_u32(&req, 4, size);
    rep_u32(&req, 8, reserved);
    _sel4_msg_to_mrs(&req);
    return seL4_Call(PD_CNODE_SLOT_ENTROPY_PD_EP,
        seL4_MessageInfo_new(MSG_ENTROPY_GET, 0, 0, _SEL4_MR_COUNT));
}

static bool query(uint32_t version, uint32_t size, uint32_t reserved, uint32_t status)
{
    seL4_MessageInfo_t reply = request(version, size, reserved);
    return seL4_MessageInfo_get_length(reply) == _SEL4_MR_COUNT &&
           !seL4_MessageInfo_get_extraCaps(reply) && !seL4_MessageInfo_get_label(reply) &&
           !seL4_GetMR(0) && seL4_GetMR(1) == 8 && seL4_GetMR(2) == status;
}

void pd_main(seL4_CPtr self, seL4_CPtr ns)
{
#ifdef AGENTOS_PC99_RECYCLE
    volatile seL4_Word *page = (volatile seL4_Word *)PC99_DIRTY_ADDRESS;
    for (unsigned i = 0; i < PC99_PAGE_WORDS; ++i) {
        if (page[i]) for (;;) seL4_Yield();
        page[i] = PC99_SENTINEL(i);
    }
#endif
    unsigned n = 0;
    for (; n < PC99_ROUNDS; ++n) {
        if (!query(AOS_ENTROPY_VERSION, n + 1, 0, AOS_ENTROPY_ERR_UNAVAILABLE) ||
            !query(0, n + 1, 0, AOS_ENTROPY_ERR_VERSION) ||
            !query(AOS_ENTROPY_VERSION, 0, 0, AOS_ENTROPY_ERR_RANGE) ||
            !query(AOS_ENTROPY_VERSION, 1, n + 1, AOS_ENTROPY_ERR_RANGE)) break;
    }
    seL4_SetMR(0, n);
#ifdef AGENTOS_PC99_REVOKE
    seL4_MessageInfo_t ack = seL4_Call(PC99_REPORT_SLOT,
        seL4_MessageInfo_new(PC99_REPORT_LABEL, 0, 0, 1));
    seL4_MessageInfo_t retry = request(AOS_ENTROPY_VERSION, 1, 0);
    bool denied = !seL4_MessageInfo_get_label(ack) && !seL4_MessageInfo_get_length(ack) &&
        !seL4_MessageInfo_get_extraCaps(ack) &&
        seL4_MessageInfo_get_label(retry) == seL4_InvalidCapability &&
        seL4_MessageInfo_get_length(retry) == 1 && !seL4_MessageInfo_get_extraCaps(retry) &&
        seL4_GetMR(0) == 0;
    seL4_SetMR(0, denied);
    seL4_Send(PC99_REPORT_SLOT, seL4_MessageInfo_new(PC99_RETRY_LABEL, 0, 0, 1));
#if defined(AGENTOS_PC99_SURVIVE) && !defined(AGENTOS_PC99_RECYCLE)
    /* No syscalls or voluntary yield until the denied write. */
    for (volatile unsigned i = 0; i < 5000000u; ++i) {}
#endif
    *(volatile uint32_t *)PC99_FAULT_ADDRESS = 1;
#else
    seL4_Send(PC99_REPORT_SLOT, seL4_MessageInfo_new(PC99_REPORT_LABEL, 0, 0, 1));
#endif
    for (;;) seL4_Yield();
}
