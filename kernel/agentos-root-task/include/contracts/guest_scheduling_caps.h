#ifndef AGENTOS_GUEST_SCHEDULING_CAPS_H
#define AGENTOS_GUEST_SCHEDULING_CAPS_H

/* Each ARM VMM shares one isolated capability exchange CNode with vm_manager.
 * Slots contain only that guest's TCB, scheduling context, VMM fault EP
 * and VSpace (the fourth slot is defined by guest_gic_caps.h).
 * The VMM never receives SchedControl or manager/root TCB authority. Root
 * populates boot objects; reconstruction must publish replacements before
 * replying to CREATE. Manager configures them between CREATE and BOOT,
 * never through a synchronous VMM callback into the waiting manager. */
#define AOS_GUEST_SCHED_EXCHANGE_CAP 494u
#define AOS_GUEST_SCHED_EXCHANGE_BITS 2u
#define AOS_GUEST_SCHED_TCB 0u
#define AOS_GUEST_SCHED_SC 1u
#define AOS_GUEST_SCHED_FAULT_EP 2u
#define AOS_GUEST_SCHED_OBJECTS 3u
#define AOS_GUEST_SCHED_CLIENTS 2u

/* Manager-only slots. The inert authority TCB has MCP=150 and never runs.
 * SchedControl caps preserve each VMM's root-selected CPU placement. */
#define AOS_GUEST_SCHED_MANAGER_CNODE 600u
#define AOS_GUEST_SCHED_AUTHORITY 601u
#define AOS_GUEST_SCHED_EXCHANGE_BASE 602u
#define AOS_GUEST_SCHED_CONTROL_BASE 604u
#define AOS_GUEST_SCHED_SCRATCH_BASE 606u
#define AOS_GUEST_SCHED_MANAGER_BITS 10u
#define AOS_GUEST_SCHED_PRIORITY 150u
/* Both scheduling authorities must reject mixed lab profiles, including
 * direct compiler overrides that bypass the board Makefile. */
#if defined(AGENTOS_CM5_WORKER_SPLIT) && (defined(AGENTOS_SOURCE_REFILLS) || \
    defined(AGENTOS_SOURCE_BLOCK_TEST) || defined(AGENTOS_RECEIVER_GROUPS))
#error Conflicting guest schedules
#endif
/* The exporter reuses the group selector for block services only.
 * vm_manager receives guest flags without the root-only group selector. */
#if defined(AGENTOS_SOURCE_REFILLS) || defined(AGENTOS_SOURCE_BLOCK_TEST)
#if defined(AGENTOS_RECEIVER_GROUPS) && AGENTOS_RECEIVER_GROUPS != 4
#error Conflicting guest schedules
#endif
#endif
#if defined(AGENTOS_CM5_WORKER_SPLIT) || defined(AGENTOS_SOURCE_REFILLS) || \
    defined(AGENTOS_SOURCE_BLOCK_TEST)
#if defined(AGENTOS_RECEIVER_REFILLS) || defined(AGENTOS_RECEIVER_SHORT_VCPU) || \
    defined(AGENTOS_RECEIVER_SHORT_VMM) || defined(AGENTOS_RECEIVER_GUEST40) || \
    defined(AGENTOS_RECEIVER_GUEST10) || defined(AGENTOS_RECEIVER_BLOCK50) || \
    defined(AGENTOS_RECEIVER_NET_PERIOD_US) || defined(AGENTOS_RECEIVER_IO10) || \
    defined(AGENTOS_RECEIVER_PATH) || defined(AGENTOS_RECEIVER_RING) || \
    defined(AGENTOS_RECEIVER_IPC)
#error Conflicting guest schedules
#endif
#endif
/* QEMU handoff lab only. Emit the effective constants in each scheduling
 * authority so the host can reject a stale or differently built peer. */
#if defined(AGENTOS_RECEIVER_GUEST10) || defined(AGENTOS_SOURCE_REFILLS)
#define AOS_RECEIVER_SCHEDULE_RECORD(role)                                      \
    static const unsigned int aos_receiver_schedule[]                           \
        __attribute__((used, section(".aos_guest_schedule"))) = {               \
            (role), AOS_GUEST_CLIENT_BUDGET_US(0), AOS_GUEST_CLIENT_PERIOD_US(0), \
            AOS_GUEST_CLIENT_BUDGET_US(1), AOS_GUEST_CLIENT_PERIOD_US(1),        \
            AOS_GUEST_SC_BITS, AOS_GUEST_SCHED_PRIORITY                          \
        }
#endif
/* QEMU handoff only. Keep allocation and broker configuration
 * identical on initial creation and reconstruction. */
#if defined(AGENTOS_RECEIVER_REFILLS) || defined(AGENTOS_SOURCE_REFILLS)
#define AOS_GUEST_SC_BITS (seL4_MinSchedContextBits + 3u)
#define AOS_GUEST_EXTRA_REFILLS seL4_MaxExtraRefills(AOS_GUEST_SC_BITS)
#else
#define AOS_GUEST_SC_BITS seL4_MinSchedContextBits
#define AOS_GUEST_EXTRA_REFILLS 0u
#endif
#ifdef AGENTOS_RECEIVER_SHORT_VCPU
/* QEMU execute-import experiment. Keep a quarter of each period. */
#define AOS_GUEST_SCHED_BUDGET_US 2500u
#define AOS_GUEST_SCHED_PERIOD_US 10000u
#else
#define AOS_GUEST_SCHED_BUDGET_US 25000u
#define AOS_GUEST_SCHED_PERIOD_US 100000u
#endif

#if defined(AGENTOS_RECEIVER_BLOCK2) && (!defined(AGENTOS_RECEIVER_GUEST56) || defined(AGENTOS_RECEIVER_BLOCK50))
#error Conflicting guest schedules
#endif
#if defined(AGENTOS_RECEIVER_GUEST56) && !defined(AGENTOS_RECEIVER_GUEST10)
#error Guest56 requires the 10 ms receiver
#endif
#if defined(AGENTOS_SOURCE_SHARE45) && (!defined(AGENTOS_SOURCE_REFILLS) || \
    defined(AGENTOS_SOURCE_VCPU50) || defined(AGENTOS_SOURCE_SPLIT35) || \
    defined(AGENTOS_RECEIVER_GUEST10) || defined(AGENTOS_RECEIVER_GUEST40) || \
    defined(AGENTOS_RECEIVER_SHORT_VMM))
#error Conflicting guest schedules
#endif
#if defined(AGENTOS_SOURCE_VCPU50) && (!defined(AGENTOS_SOURCE_REFILLS) || \
    defined(AGENTOS_SOURCE_SPLIT35) || defined(AGENTOS_RECEIVER_GUEST10) || \
    defined(AGENTOS_RECEIVER_GUEST40) || defined(AGENTOS_RECEIVER_SHORT_VMM))
#error Conflicting guest schedules
#endif
#ifdef AGENTOS_SOURCE_VCPU50
#define AOS_GUEST_CLIENT_PERIOD_US(client) ((client) == 0u ? 50000u : AOS_GUEST_SCHED_PERIOD_US)
#elif defined(AGENTOS_RECEIVER_GUEST10)
#ifndef AGENTOS_RECEIVER_GUEST40
#error Short primary period requires the split reservation
#endif
#define AOS_GUEST_CLIENT_PERIOD_US(client) ((client) == 0u ? 10000u : AOS_GUEST_SCHED_PERIOD_US)
#else
#define AOS_GUEST_CLIENT_PERIOD_US(client) AOS_GUEST_SCHED_PERIOD_US
#endif

/* Only the explicit single-active-guest profiles (share45 and guest56)
 * reduce the secondary reservation. Never lend a running guest budget. */
#if defined(AGENTOS_SOURCE_SPLIT35) && (!defined(AGENTOS_SOURCE_REFILLS) || \
    defined(AGENTOS_RECEIVER_GUEST10) || defined(AGENTOS_RECEIVER_SHORT_VMM))
#error Source split requires the export refill profile
#endif
#if defined(AGENTOS_CM5_WORKER_SPLIT) || defined(AGENTOS_SOURCE_SPLIT35)
#if defined(AGENTOS_RECEIVER_GUEST40) || defined(AGENTOS_RECEIVER_SHORT_VCPU) || \
    defined(AGENTOS_RECEIVER_REFILLS)
#error Conflicting guest schedules
#endif
#define AOS_PRIMARY_MONITOR_BUDGET_US 15000u
#define AOS_GUEST_CLIENT_BUDGET_US(client) ((client) == 0u ? 35000u : AOS_GUEST_SCHED_BUDGET_US)
#elif defined(AGENTOS_RECEIVER_GUEST40)
#if !defined(AGENTOS_RECEIVER_REFILLS) || defined(AGENTOS_RECEIVER_SHORT_VCPU)
#error Invalid guest share experiment
#endif
#define AOS_PRIMARY_MONITOR_BUDGET_US 1000u
#ifdef AGENTOS_RECEIVER_BLOCK2
#define AOS_GUEST_CLIENT_BUDGET_US(client) ((client) == 0u ? 5600u : 2000u)
#elif defined(AGENTOS_RECEIVER_GUEST56)
#define AOS_GUEST_CLIENT_BUDGET_US(client) ((client) == 0u ? 5600u : 5000u)
#elif defined(AGENTOS_RECEIVER_GUEST10)
#define AOS_GUEST_CLIENT_BUDGET_US(client) ((client) == 0u ? 3600u : AOS_GUEST_SCHED_BUDGET_US)
#else
#define AOS_GUEST_CLIENT_BUDGET_US(client) ((client) == 0u ? AOS_GUEST_CLIENT_PERIOD_US(0) * 2u / 5u : AOS_GUEST_SCHED_BUDGET_US)
#endif
#elif defined(AGENTOS_SOURCE_SHARE45)
#define AOS_PRIMARY_MONITOR_BUDGET_US 2500u
#define AOS_GUEST_CLIENT_BUDGET_US(client) ((client) == 0u ? 45000u : 5000u)
#elif defined(AGENTOS_SOURCE_VCPU50)
#define AOS_PRIMARY_MONITOR_BUDGET_US 2500u
#define AOS_GUEST_CLIENT_BUDGET_US(client) ((client) == 0u ? 12500u : AOS_GUEST_SCHED_BUDGET_US)
#else
#define AOS_PRIMARY_MONITOR_BUDGET_US 2500u
#define AOS_GUEST_CLIENT_BUDGET_US(client) AOS_GUEST_SCHED_BUDGET_US
#endif

#endif
