#include <platform/guest_scheduling.h>
#include <assert.h>
#include <stdio.h>

static unsigned client, calls, fail_at, live, configured, scheduled, deletes;
static bool fail(void) { return ++calls == fail_at; }
seL4_Error seL4_CNode_Copy(seL4_CPtr root, seL4_Word slot, uint8_t depth,
    seL4_CPtr source, seL4_Word index, uint8_t source_depth, seL4_Word rights)
{
    assert(root == AOS_GUEST_SCHED_MANAGER_CNODE && depth == AOS_GUEST_SCHED_MANAGER_BITS);
    assert(source == AOS_GUEST_SCHED_EXCHANGE_BASE + client);
    assert(index < AOS_GUEST_SCHED_OBJECTS && slot == AOS_GUEST_SCHED_SCRATCH_BASE + index);
    assert(source_depth == AOS_GUEST_SCHED_EXCHANGE_BITS && rights == seL4_AllRights);
    assert(!configured && !scheduled && !deletes && !(live & (1u << index)));
    if (fail()) return 1;
    live |= 1u << index;
    return seL4_NoError;
}
seL4_Error seL4_SchedControl_ConfigureFlags(seL4_CPtr control, seL4_CPtr sc,
    seL4_Word budget, seL4_Word period, seL4_Word extra,
    seL4_Word badge, seL4_Word flags)
{
    assert(live == 7 && !scheduled && !deletes);
    assert(control == AOS_GUEST_SCHED_CONTROL_BASE + client);
    assert(sc == AOS_GUEST_SCHED_SCRATCH_BASE + AOS_GUEST_SCHED_SC);
#ifdef AGENTOS_CM5_WORKER_SPLIT
    assert(period == 100000 && !badge && !flags);
    assert(budget == (client == 0 ? 35000u : 25000u));
    assert(AOS_PRIMARY_MONITOR_BUDGET_US == 15000u);
    if (client == 0) assert(budget + AOS_PRIMARY_MONITOR_BUDGET_US == period / 2u);
#elif defined(AGENTOS_SOURCE_SHARE45)
    assert(period == 100000u && !badge && !flags);
    assert(budget == (client == 0 ? 45000u : 5000u));
#elif defined(AGENTOS_SOURCE_VCPU50)
    assert(period == (client == 0 ? 50000u : 100000u) && !badge && !flags);
    assert(budget == period / 4u);
#elif defined(AGENTOS_RECEIVER_GUEST56)
    assert(period == (client == 0 ? 10000u : 100000u) && !badge && !flags);
#ifdef AGENTOS_RECEIVER_BLOCK2
    assert(budget == (client == 0 ? 5600u : 2000u));
#else
    assert(budget == (client == 0 ? 5600u : 5000u));
#endif
    assert(AOS_PRIMARY_MONITOR_BUDGET_US == 1000u);
#elif defined(AGENTOS_RECEIVER_GUEST40)
#ifdef AGENTOS_RECEIVER_GUEST10
    assert(period == (client == 0 ? 10000u : 100000u) && !badge && !flags);
    assert(budget == (client == 0 ? 3600u : 25000u));
#else
    assert(period == 100000 && !badge && !flags);
    assert(budget == (client == 0 ? 40000u : 25000u));
#endif
    assert(AOS_PRIMARY_MONITOR_BUDGET_US == 1000u);
#ifdef AGENTOS_RECEIVER_GUEST10
    if (client == 0) assert(budget + AOS_PRIMARY_MONITOR_BUDGET_US == 4600u);
#else
    if (client == 0) assert(budget + AOS_PRIMARY_MONITOR_BUDGET_US * (period / 10000u) == period / 2u);
#endif
#elif defined(AGENTOS_RECEIVER_SHORT_VCPU)
    assert(budget == 2500 && period == 10000 && !badge && !flags);
#else
    assert(budget == 25000 && period == 100000 && !badge && !flags);
#endif
#if defined(AGENTOS_RECEIVER_REFILLS) || defined(AGENTOS_SOURCE_REFILLS)
    assert(AOS_GUEST_SC_BITS == 10u);
    assert(extra == 56);
#else
    assert(AOS_GUEST_SC_BITS == 7u);
    assert(!extra);
#endif
    configured++;
    return fail() ? 1 : seL4_NoError;
}
seL4_Error seL4_TCB_SetSchedParams(seL4_CPtr tcb, seL4_CPtr authority,
    seL4_Word mcp, seL4_Word priority, seL4_CPtr sc, seL4_CPtr fault)
{
    assert(live == 7 && configured == 1 && !deletes);
    assert(tcb == AOS_GUEST_SCHED_SCRATCH_BASE + AOS_GUEST_SCHED_TCB);
    assert(authority == AOS_GUEST_SCHED_AUTHORITY && mcp == 150 && priority == 150);
    assert(sc == AOS_GUEST_SCHED_SCRATCH_BASE + AOS_GUEST_SCHED_SC);
    assert(fault == AOS_GUEST_SCHED_SCRATCH_BASE + AOS_GUEST_SCHED_FAULT_EP);
    scheduled++;
    return fail() ? 1 : seL4_NoError;
}
seL4_Error seL4_CNode_Delete(seL4_CPtr root, seL4_Word slot, uint8_t depth)
{
    assert(root == AOS_GUEST_SCHED_MANAGER_CNODE && depth == AOS_GUEST_SCHED_MANAGER_BITS);
    unsigned index = slot - AOS_GUEST_SCHED_SCRATCH_BASE;
    assert(index < AOS_GUEST_SCHED_OBJECTS && (live & (1u << index)));
    deletes++;
    if (fail()) return 1;
    live &= ~(1u << index);
    return seL4_NoError;
}
int main(void)
{
    assert(!aos_guest_scheduling_configure(AOS_GUEST_SCHED_CLIENTS) && !calls);
    for (client = 0; client < AOS_GUEST_SCHED_CLIENTS; client++) {
        for (fail_at = 0; fail_at <= 8; fail_at++) {
            calls = live = configured = scheduled = deletes = 0;
            assert(aos_guest_scheduling_configure(client) == (fail_at == 0));
            if (fail_at <= 3 && fail_at) {
                assert(!configured && !scheduled && deletes == fail_at - 1);
            } else {
                assert(configured == 1 && deletes == 3);
                assert(scheduled == (fail_at == 4 ? 0u : 1u));
            }
            assert((live != 0) == (fail_at >= 6));
        }
    }
    puts("PASS: guest scheduling uses owner-specific caps and fixed policy, fails closed and cleans scratch copies");
}
