/*
 * main.c — agentOS root task boot sequence
 *
 * This is the first user-mode code executed after the seL4 microkernel
 * completes its own boot.  seL4 places a pointer to the seL4_BootInfo
 * structure in a well-known register, then jumps to the root task's
 * _start entry point (defined at the bottom of this file).
 *
 * Boot sequence (implemented in root_task_main):
 *
 *   1. ut_alloc_init     — seed the untyped memory allocator from BootInfo
 *   2. cap_acct_init     — initialise capability ownership tracking
 *   3. ep_alloc_init     — initialise the endpoint pool (256 slots)
 *   4. per-PD loop       — for each PD in system order:
 *        a. create VSpace
 *        b. allocate + map IPC buffer frame
 *        c. allocate CNode for the PD
 *        d. locate embedded ELF in BootInfo extra regions
 *        e. load ELF into VSpace; receive entry point and stack top
 *        f. create and configure TCB (CSpace + VSpace + IPC buffer)
 *        g. distribute initial endpoint caps into PD's CNode
 *        h. record all new caps in the accounting tree
 *        i. write initial registers and start the PD thread
 *   5. idle loop         — seL4_Yield() forever
 *
 * The nameserver PD is always pd[0] in the system descriptor, so it is
 * started before any other PD and can accept registration calls
 * immediately.
 *
 * No libc.  No microkit.h.  Pure seL4 invocations only.
 *
 * Copyright (c) 2026 The agentOS Project
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include "boot_info.h"       /* seL4_BootInfo, seL4_Yield, object type constants */
#include "contracts/guest_execution_caps.h"
#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
#include "x86_guest_objects.h"
#endif
#if defined(__x86_64__) && defined(AGENTOS_X86_VTX)
#include "contracts/x86_vtx_proof.h"
#endif
#include "sel4_boot.h"       /* seL4_IRQControl_Get, seL4_IRQHandler_Ack, etc.   */
#include "ut_alloc.h"        /* ut_alloc_init, ut_alloc                          */
#include "pd_vspace.h"       /* pd_vspace_create, pd_vspace_load_elf              */
#include "pd_tcb.h"          /* pd_tcb_create, pd_tcb_set_regs, pd_tcb_start      */
#include "ep_alloc.h"        /* ep_alloc_init, ep_alloc_for_service, ep_mint_badge */
#include "cap_accounting.h"  /* cap_acct_init, cap_acct_record                    */
#include "cap_audit.h"       /* handle_cap_audit, handle_cap_audit_guest,
                                cap_tree_verify_all_pds                            */
#include "system_desc.h"     /* system_desc_t, pd_desc_t, SVC_ID_*, PD_IRQHANDLER_SLOT_BASE */
#include "agentos.h"         /* sel4_dbg_puts                                    */
#include "contracts/cc_contract.h" /* cc_pd VirtIO startup ABI                    */
#include <platform/blk_host_layout.h> /* host block MMIO/shared DMA layout       */
#include "x86_host_pci.h"
#include <platform/blk_layout.h>      /* shared sDDF block region (VMMs + blk_virt) */
#include <platform/serial_virt_layout.h>
#include "contracts/queue_rebind_caps.h"
#ifdef AGENTOS_CAP_LEND_TEST
#include "contracts/cap_lend_test.h"
/* Task 3 sync pair (see cap_lend_test.h's AOS_CAP_LEND_DONE_NTFN_SLOT /
 * AOS_CAP_LEND_REVOKED_NTFN_SLOT doc comment): one Notification object per
 * direction, allocated once and copied with reduced, direction-specific
 * rights into each of cap_lend_lender's and cap_lend_borrower's own
 * CNodes below. */
static seL4_CPtr g_cap_lend_done_ntfn = seL4_CapNull;
static seL4_CPtr g_cap_lend_revoked_ntfn = seL4_CapNull;
#endif
#ifdef AGENTOS_CHILD_SPAWN_TEST
#include "contracts/child_spawn_contract.h"
/*
 * Tie T6's slot numbering to root's own, which child_spawn_contract.h
 * cannot do for itself (it is included by the child, which must not pull in
 * system_desc.h). T6's fixed grants start at 44 and so numerically overlap
 * PD_CNODE_SLOT_NET_SECONDARY_NOTIFY (44) .. PD_CNODE_SLOT_ENTROPY_PD_EP
 * (47), and its scratch range runs past PD_IRQHANDLER_SLOT_BASE (64). Both
 * are safe for one reason only: root populates those slots solely for a PD
 * of the matching role, and child_spawn_parent is none of them and has
 * irq_count == 0. T5 relies on the same property for slots 45-54.
 *
 * What is NOT safe is a slot root fills for EVERY PD. Those are
 * PD_CNODE_SLOT_NAMESERVER_EP (0), PD_CNODE_SLOT_SERIAL_EP (1) and
 * AOS_LOG_NOTIFY_CAP (31); if a future one lands anywhere in 44..79,
 * child_spawn_parent's untyped pool, ASID pool or fault endpoint is
 * silently clobbered and the only symptom is a spawn failure in an image
 * nothing builds by default. Assert the three known ones stay clear, so
 * that mistake is a compile error rather than a 300-second timeout.
 */
_Static_assert(PD_CNODE_SLOT_NAMESERVER_EP < AOS_CHILD_SPAWN_SELF_CNODE_SLOT &&
               PD_CNODE_SLOT_SERIAL_EP < AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
               "a slot root fills for every PD must not land inside "
               "child_spawn_parent's T6 slot range");
#endif
#include <platform/serial_uart.h>
#include "boot_manifest.h"   /* aos_boot_manifest_validate/_find (T3 image verification) */
#include "ed25519_verify.h"  /* ed25519_verify — manifest signature check                */
#include "sha256_mini.h"     /* sha256_mini — per-PD ELF digest                          */
#include "contracts/trust_anchor.h" /* aos_anchor_* tier contract (T10)                  */
#include "boot_manifest_pubkey.h" /* GENERATED by xtask gen-pd-bundle: AOS_BOOT_TRUST_ANCHOR_TIER, */
                                   /* AOS_BOOT_MANIFEST_{VENDOR,MOK}_{PUBKEY,PRESENT}, _DEV_SIGNED */
#ifdef AGENTOS_GUEST_INPUT
#include <platform/input.h>
#define INPUT_PEERS (AOS_INPUT_CLIENTS + 1u)
static seL4_CPtr g_input_frames[INPUT_PEERS];
/* CC and service wait independently; VMM input wakes use their bound objects. */
static seL4_CPtr g_input_notify[2];
_Static_assert(PD_CNODE_SLOT_INPUT_WAIT > PD_CNODE_SLOT_FB_PEER_NOTIFY + 2u &&
               PD_CNODE_SLOT_INPUT_PEER_NOTIFY + INPUT_PEERS <= PD_IRQHANDLER_SLOT_BASE,
               "input caps must not overlap framebuffer or IRQ slots");
#endif
#if defined(AGENTOS_FRAMEBUFFER_TEST) || defined(AGENTOS_GUEST_GRAPHICS)
#define AGENTOS_FRAMEBUFFER_ENABLED 1
#include <platform/framebuffer.h>
#include <platform/framebuffer_observer.h>
#include <platform/framebuffer_isolation_probe.h>
#define FB_PEERS (AOS_FB_CLIENTS + 1u)
#define FB_ARENA_FRAMES (AOS_FB_ARENA_FRAMES + AOS_FB_SNAPSHOT_FRAMES)
static seL4_CPtr g_framebuffer_frames[FB_PEERS];
static seL4_CPtr g_framebuffer_arena[FB_ARENA_FRAMES];
/* Dedicated objects: a framebuffer wait must not consume a VMM's bound
 * network/block/console wakeups while servicing a synchronous GPU command. */
static seL4_CPtr g_framebuffer_notify[FB_PEERS + 1u];
#endif
#include <contracts/serial_virt_contract.h>
#ifdef AGENTOS_DISPLAY_RAMFB
#include <platform/display_layout.h>
static seL4_CPtr g_display_banks[4],g_display_dma,g_display_queue,g_display_mmio;
static seL4_CPtr g_display_notify[2];
_Static_assert(PD_CNODE_SLOT_DISPLAY_WAIT>PD_CNODE_SLOT_INPUT_PEER_NOTIFY+2u &&
               PD_CNODE_SLOT_DISPLAY_PEER_NOTIFY<PD_IRQHANDLER_SLOT_BASE,
               "display notification slots overlap existing capabilities");
#endif
#include <contracts/blk_virt_contract.h>
#include <platform/vmm_isolation_probe.h>
#include <platform/native_net_isolation_probe.h>
#include <platform/operator_isolation_probe.h>
#include <platform/log_isolation_probe.h>
#ifdef AGENTOS_LOG_RINGS
#include <platform/log_ring.h>
#ifdef AGENTOS_FRAMEBUFFER_ENABLED
_Static_assert(PD_CNODE_SLOT_FB_WAIT != AOS_LOG_NOTIFY_CAP &&
               PD_CNODE_SLOT_FB_PEER_NOTIFY > AOS_LOG_NOTIFY_CAP &&
               PD_CNODE_SLOT_FB_PEER_NOTIFY + FB_PEERS <= PD_IRQHANDLER_SLOT_BASE,
               "framebuffer caps must not overlap logs or IRQ handlers");
#endif
#ifdef AGENTOS_CHILD_SPAWN_TEST
/* The third "every PD" slot, completing the block near the
 * child_spawn_contract.h include above -- asserted here because
 * AOS_LOG_NOTIFY_CAP only becomes visible with this header. */
_Static_assert(AOS_LOG_NOTIFY_CAP < AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
               "the per-PD log notification slot must not land inside "
               "child_spawn_parent's T6 slot range");
#endif
#endif
#include <contracts/virtualizer_authority.h>
#include <contracts/net_virt_contract.h>
#include <contracts/vnet_control.h>
#if defined(AGENTOS_FRAMEBUFFER_ISOLATION_PROBE)
#define ROOT_FAULT_PROBE 1
#define ROOT_PROBE_NATIVE 4
#define ROOT_PROBE_CLIENT AOS_FB_PROBE_CLIENT
#define ROOT_PROBE_BADGE AOS_FB_PROBE_BADGE
#define ROOT_PROBE_ADDRESS AOS_FB_PROBE_ADDRESS
#define ROOT_PROBE_WRITE AOS_FB_PROBE_WRITE
#define ROOT_PROBE_MESSAGE AOS_FB_PROBE_MESSAGE
#elif defined(AGENTOS_LOG_ISOLATION_PROBE)
#define ROOT_FAULT_PROBE 1
#define ROOT_PROBE_NATIVE (AGENTOS_LOG_ISOLATION_PROBE == 4 ? 6 : 3)
#define ROOT_PROBE_CLIENT 0u
#define ROOT_PROBE_BADGE AOS_LOG_PROBE_BADGE
#define ROOT_PROBE_ADDRESS AOS_LOG_PROBE_ADDRESS
#define ROOT_PROBE_WRITE AOS_LOG_PROBE_WRITE
#define ROOT_PROBE_MESSAGE AOS_LOG_PROBE_MESSAGE
#elif defined(AGENTOS_OPERATOR_ISOLATION_PROBE)
#define ROOT_FAULT_PROBE 1
#define ROOT_PROBE_NATIVE 3
#define ROOT_PROBE_CLIENT 0u
#define ROOT_PROBE_BADGE AOS_OPERATOR_PROBE_BADGE
#define ROOT_PROBE_ADDRESS AOS_OPERATOR_PROBE_ADDRESS
#define ROOT_PROBE_WRITE AOS_OPERATOR_PROBE_WRITE
#define ROOT_PROBE_MESSAGE AOS_OPERATOR_PROBE_MESSAGE
#elif defined(AGENTOS_INSPECT_WRITE_PROBE)
#define ROOT_FAULT_PROBE 1
#define ROOT_PROBE_NATIVE 2
#define ROOT_PROBE_CLIENT 0u
#define ROOT_PROBE_BADGE 0xa0540001u
#define ROOT_PROBE_ADDRESS AOS_INSPECT_BOOT_VA
#define ROOT_PROBE_WRITE 1u
#define ROOT_PROBE_MESSAGE "[rt] inspect: expected read-only page write fault verified\n"
#elif defined(AGENTOS_AUTHORITY_WRITE_PROBE)
#define ROOT_FAULT_PROBE 1
#define ROOT_PROBE_NATIVE 2
#define ROOT_PROBE_CLIENT 0u
#define ROOT_PROBE_BADGE 0xa0540002u
#define ROOT_PROBE_ADDRESS AOS_AUTHORITY_BOOT_VA
#define ROOT_PROBE_WRITE 1u
#define ROOT_PROBE_MESSAGE "[rt] authority: expected read-only page write fault verified\n"
#elif defined(AGENTOS_NATIVE_NET_ISOLATION_PROBE)
#define ROOT_FAULT_PROBE 1
#define ROOT_PROBE_NATIVE 1
#define ROOT_PROBE_CLIENT 2u
#define ROOT_PROBE_BADGE AOS_NATIVE_NET_PROBE_BADGE
#define ROOT_PROBE_ADDRESS AOS_NATIVE_NET_PROBE_ADDRESS
#define ROOT_PROBE_WRITE AOS_NATIVE_NET_PROBE_WRITE
#ifdef AGENTOS_TILE_NET
#define TILE_MODE_TEXT_(x) #x
#define TILE_MODE_TEXT(x) TILE_MODE_TEXT_(x)
#define ROOT_PROBE_MESSAGE "[rt] compute parent fault verified mode=" \
    TILE_MODE_TEXT(AGENTOS_NATIVE_NET_ISOLATION_PROBE) " ok\n"
#else
#define ROOT_PROBE_MESSAGE AOS_NATIVE_NET_PROBE_MESSAGE
#endif
#elif defined(AOS_VMM_ISOLATION_PROBE)
#define ROOT_FAULT_PROBE 1
#define ROOT_PROBE_NATIVE 0
#define ROOT_PROBE_CLIENT AOS_VMM_PROBE_CLIENT
#define ROOT_PROBE_BADGE AOS_VMM_PROBE_BADGE
#define ROOT_PROBE_ADDRESS AOS_VMM_PROBE_ADDRESS
#define ROOT_PROBE_WRITE AOS_VMM_PROBE_WRITE
#define ROOT_PROBE_MESSAGE AOS_VMM_PROBE_MESSAGE
#elif defined(AGENTOS_CAP_LEND_TEST)
/* T5 Task 3 target proof, Probe 2: after the lender's aos_cap_lend_revoke()
 * tears down the whole derivation subtree, cap_lend_borrower's next access
 * at the lent VA must fault -- a plain read, so WRITE=0 -- and this is the
 * ONLY event that may emit AOS_CAP_LEND_MARKER_ROOT_FAULT_VERIFIED: exact
 * badge, address and direction, observed by the root task independently of
 * the borrower PD (which never returns control after this fault).
 *
 * Provenance, not just shape. Root mints this badged derivative of
 * g_fault_ep into a slot in its OWN CNode (the pd_fault_ep block below)
 * and installs it on cap_lend_borrower's TCB with its own
 * seL4_TCB_SetSchedParams. The borrower never receives a copy -- a fault
 * handler lives in the TCB object, not in any CSpace -- and no PD holds a
 * capability to g_fault_ep either, so AOS_CAP_LEND_PROBE_BADGE cannot
 * reach root's fault loop except by a kernel-generated fault IPC.
 * Comments elsewhere in this tree once said T5 shared T6's forgeability
 * gap; that was wrong, and T6 has since been brought to this same
 * shape. */
#define ROOT_FAULT_PROBE 1
#define ROOT_PROBE_NATIVE 5
#define ROOT_PROBE_CLIENT 0u
#define ROOT_PROBE_BADGE AOS_CAP_LEND_PROBE_BADGE
#define ROOT_PROBE_ADDRESS AOS_CAP_LEND_FRAME_VA
#define ROOT_PROBE_WRITE 0u
#define ROOT_PROBE_MESSAGE AOS_CAP_LEND_MARKER_ROOT_FAULT_VERIFIED
#elif defined(AGENTOS_CHILD_SPAWN_TEST)
/* T6 Task 3 target proof, Probe 2: the child domain child_spawn_parent
 * created at run time reads AOS_CHILD_SPAWN_WITHHELD_VA -- a page its
 * parent deliberately never mapped and never endowed -- and must fault. A
 * plain read, so WRITE=0. The late writer instead stores to the withdrawn
 * gift mapping and must fault with WRITE=1. The marker is emitted by the ROOT TASK -- not by
 * the child, which never returns control after this fault and has no
 * serial capability with which to say anything in any case, and not by the
 * parent, whose own report would be worth nothing.
 *
 * The badge comes from the fault endpoint ROOT installs on the CHILD's
 * TCB itself, from root's own CSpace, in the single-shot installer
 * service near the end of this file. child_spawn_parent holds no
 * capability to g_fault_ep or to any derivative of it -- only a
 * Send+Grant capability on a SEPARATE endpoint object it uses to hand
 * root the child's TCB. ROOT_PROBE_NATIVE deliberately matches no PD in
 * the pd_fault_ep selection block below: child_spawn_parent itself keeps
 * the ordinary unbadged fault endpoint, so a fault by the PARENT can
 * never be mistaken for the child's.
 *
 * What this oracle asserts -- and what it does not. It asserts the exact
 * SHAPE of the event: badge, seL4_Fault_VMFault label, faulting address,
 * PrefetchFault clear and FSR WnR direction. It now ALSO asserts that
 * the KERNEL produced it: no PD can name g_fault_ep, so
 * AOS_CHILD_SPAWN_PROBE_BADGE cannot appear on this loop as the result
 * of any seL4_Send a PD is able to issue. (Stripping send rights from a
 * copy handed to the parent was tried first and does not work -- seL4's
 * MCS validFaultHandler() requires Send plus Grant or GrantReply, and
 * such a copy is refused with seL4_InvalidCapability at
 * seL4_TCB_SetSchedParams. The fix is to not hand out a copy at all.)
 *
 * The residual, stated plainly: root cannot tell one of the parent's
 * threads from another, so the parent chooses WHICH TCB it presents to
 * the installer. A PD in this position could present a thread of its own
 * and have it take a genuine read fault at the probe address. So the
 * marker now means "a thread created by child_spawn_parent really took
 * an unmapped read fault at this exact address, as reported by the
 * kernel"; it does not, by itself, prove that thread was the child. That
 * it was the child rests on child_spawn_parent being the test's own
 * code, and on Step 5's non-vacuity run, in which the marker disappeared
 * the moment the withheld page was mapped.
 *
 * AGENTOS_CAP_LEND_TEST's ROOT_PROBE_NATIVE 5 above never had the
 * forgeability problem in the first place: there root mints the badged
 * endpoint into a slot in its OWN CNode and installs it on the
 * borrower's TCB with its own seL4_TCB_SetSchedParams, so the borrower
 * never held a sendable copy either. Earlier comments in this tree
 * claimed T5 shared the gap; they were wrong. */
#define ROOT_FAULT_PROBE 1
#define ROOT_PROBE_NATIVE 6
#define ROOT_PROBE_CLIENT 0u
#define ROOT_PROBE_BADGE AOS_CHILD_SPAWN_PROBE_BADGE
#ifdef AGENTOS_CHILD_LATE_WRITE
#define ROOT_PROBE_ADDRESS AOS_CHILD_SPAWN_LATE_VA
#define ROOT_PROBE_WRITE 1u
#define ROOT_PROBE_MESSAGE AOS_CHILD_SPAWN_LATE_FAULT
#else
#define ROOT_PROBE_ADDRESS AOS_CHILD_SPAWN_WITHHELD_VA
#define ROOT_PROBE_WRITE 0u
#define ROOT_PROBE_MESSAGE AOS_CHILD_SPAWN_MARKER_ROOT_FAULT_VERIFIED
#endif
#endif
#if defined(ROOT_FAULT_PROBE) || defined(__aarch64__)
#include "serial_log.h"
#endif
#include <platform/net_host_layout.h> /* host net MMIO/private DMA/shared bridge */
#include <platform/entropy_host_layout.h> /* host entropy MMIO/queue layout       */
#include <platform/guest_memory_layout.h> /* guest GPA and VMM HVA windows        */
#include "pd_startup_record.h" /* pd_startup_record_t, PD_STARTUP_RECORD_VA      */
#include <platform/inspect.h>
#include <platform/authority.h>
#include <platform/fault_ring.h> /* fault_handler's private ring region          */
#include "authority_kindmap.h" /* aos_authority_kind_from_sel4                    */
#include <stdint.h>

/*
 * g_audit_mr_vaddr — virtual address of the shared capability audit memory region.
 *
 * Set during boot from the system descriptor's shmem layout before any caller
 * can invoke OP_CAP_AUDIT or OP_CAP_AUDIT_GUEST.  In the current build this
 * defaults to 0 (no live target); the simulator and hardware builds override
 * it via their respective shmem mapping steps.
 *
 * cap_audit.c references this symbol via `extern uintptr_t g_audit_mr_vaddr`.
 */
uintptr_t g_audit_mr_vaddr = 0u;

/* ── System descriptor selection ─────────────────────────────────────────── */

/*
 * Choose the correct system descriptor at compile time.
 */
#if defined(BOARD_qemu_virt_aarch64)
extern const system_desc_t system_desc_aarch64;
#define SYSTEM_DESC (&system_desc_aarch64)
#elif defined(__x86_64__)
extern const system_desc_t system_desc_x86_64;
#define SYSTEM_DESC (&system_desc_x86_64)
#else
extern const system_desc_t system_desc_riscv64;
#define SYSTEM_DESC (&system_desc_riscv64)
#endif

/* ── CNode slot layout ────────────────────────────────────────────────────── */

/*
 * The root task's own CNode contains:
 *   Slots 0 .. seL4_NumInitialCaps-1   — kernel well-known caps (fixed)
 *   Slots seL4_NumInitialCaps onwards  — boot caps (user image frames, untypeds)
 *   Slots bi->empty.start onwards      — free for root-task use
 *
 * g_cap_base is set to bi->empty.start after ut_alloc_init so that all
 * PD_SLOT_* calculations fall within the genuinely-free range.
 * This avoids clobbering boot caps that the kernel placed between
 * seL4_NumInitialCaps and bi->empty.start.
 */
static seL4_Word g_cap_base;  /* set to bi->empty.start in root_task_main */
#define CAP_ROOT_INITIAL_BASE  g_cap_base
#define SLOTS_PER_PD           6u    /* CNODE + TCB + VSPACE + IPC_FRAME + SC + NTFN */

/* Slot layout per PD index i (base + i * SLOTS_PER_PD + offset): */
#define PD_SLOT_CNODE(i)      (CAP_ROOT_INITIAL_BASE + (seL4_Word)(i) * SLOTS_PER_PD + 0u)
#define PD_SLOT_TCB(i)        (CAP_ROOT_INITIAL_BASE + (seL4_Word)(i) * SLOTS_PER_PD + 1u)
#define PD_SLOT_VSPACE(i)     (CAP_ROOT_INITIAL_BASE + (seL4_Word)(i) * SLOTS_PER_PD + 2u)
#define PD_SLOT_IPC_FRAME(i)  (CAP_ROOT_INITIAL_BASE + (seL4_Word)(i) * SLOTS_PER_PD + 3u)
#define PD_SLOT_SC(i)         (CAP_ROOT_INITIAL_BASE + (seL4_Word)(i) * SLOTS_PER_PD + 4u)
#define PD_SLOT_NTFN(i)       (CAP_ROOT_INITIAL_BASE + (seL4_Word)(i) * SLOTS_PER_PD + 5u)

/* VMM-private caps installed into profile-backed VMM CSpaces.
 *
 * These slots deliberately match the fixed libvmm registration offsets used
 * by the VMM PDs.  They are well above the low service/IRQ slots and fit in
 * the VMM PDs' 1024-slot CNodes.
 */
#define VMM_GUEST_TCB_SLOT_BASE   AOS_GUEST_TCB_CAP_BASE
#define VMM_GUEST_VCPU_SLOT_BASE  AOS_GUEST_VCPU_CAP_BASE
#define VMM_FAULT_BADGE_BASE      (1ULL << 62)
/* Guest TCB IPC buffer: next 4K after the debug UART page. Must not share
 * the VMM thread's buffer — seL4 forbids two TCBs on one IPC page, and a
 * guest VMFault would clobber in-flight VMM syscalls. L1 for
 * [0x10000000, 0x11FFFFF] is already installed with the VMM IPC mapping. */
#define VMM_GUEST_IPC_BUF_VA      AOS_GUEST_IPC_BUFFER_VA

/* Active PD scheduling defaults.
 *
 * Most agentOS PDs are short-running IPC servers, so the conservative 1% CPU
 * default keeps the system responsive while preventing an accidental busy loop
 * from monopolising the board. VMM PDs and their guest TCBs are different:
 * booting a real guest is CPU-bound between VM exits. Give them enough budget
 * to make E2E boot progress, while retaining a periodic gap for lower-priority
 * infrastructure PDs.
 */
#define PD_DEFAULT_SC_BUDGET_US   10000u
#define PD_DEFAULT_SC_PERIOD_US   1000000u
/* Bound the replenishment interval for synchronous PL011 calls while
 * keeping the service's 1% share. Explicit lab profiles override this. */
#define PL011_SC_BUDGET_US 5000u
#define PL011_SC_PERIOD_US 500000u
_Static_assert(2u * PL011_SC_BUDGET_US == PD_DEFAULT_SC_BUDGET_US &&
               2u * PL011_SC_PERIOD_US == PD_DEFAULT_SC_PERIOD_US,
               "PL011 scheduling share changed");
/* Frame transfers repeatedly wake/preempt a service. A one-second period
 * and minimum refill storage turn those short exchanges into long sleeps.
 * Keep a finite 10% CPU ceiling with a short replenishment period. */
#define FRAMEBUFFER_SC_BUDGET_US  1000u
#define FRAMEBUFFER_SC_PERIOD_US  10000u
/* CC relays bulk framebuffer data as well as control traffic. Retain the
 * qualified 1 ms / 10 ms cadence and finite 10% CPU ceiling. The shorter
 * 100 us / 1 ms candidate failed combined SDK qualification; see the
 * sdk-cadence-control receipt. Priority and refill storage are unchanged. */
#define CC_SC_BUDGET_US           1000u
#define CC_SC_PERIOD_US           10000u
_Static_assert(CC_SC_BUDGET_US * 10u == CC_SC_PERIOD_US,
               "CC scheduling must retain a finite 10 percent CPU ceiling");
/*
 * Each VMM gets one sched context for the VMM PD and one for the guest vCPU.
 * A 90% budget works for a single guest but overcommits the single-core QEMU
 * E2E path when both configured guests run together. Keep the pair small enough
 * that two guests can make forward progress concurrently.
 */
#ifdef AGENTOS_RECEIVER_SHORT_VCPU
#if !defined(CONFIG_KERNEL_MCS) || !defined(__aarch64__) || AGENTOS_RECEIVER_GROUPS != 7
#error Short vCPU periods require the seven-service ARM MCS receiver
#endif
#define VMM_SC_BUDGET_US          2500u
#define VMM_SC_PERIOD_US          10000u
#else
#define VMM_SC_BUDGET_US          25000u
#define VMM_SC_PERIOD_US          100000u
#endif
_Static_assert(VMM_SC_BUDGET_US * 4u == VMM_SC_PERIOD_US, "VMM CPU share changed");
#define X86_NET_SC_BUDGET_US      100u
#define X86_NET_SC_PERIOD_US      1000u
_Static_assert(X86_NET_SC_BUDGET_US * 10u == X86_NET_SC_PERIOD_US,
               "x86 polling NIC must retain a ten percent CPU ceiling");
/*
 * Guest fault senders share the VMM endpoint with vm_manager control calls.
 * Keep the relay path monotonic above guests: cc_pd 164, vibe_engine 165,
 * vm_manager 170, then the VMM PD at 250.  This prevents active device
 * services at priority 160 from starving a downstream lifecycle call.
 * An always-faulting guest therefore cannot starve CONSOLE_DRAIN, SUSPEND,
 * or DESTROY requests indefinitely.
 */
#define VMM_GUEST_PRIORITY        150u

/*
 * Number of PD slots reserved statically.  We size for SYSTEM_MAX_PDS
 * so the slot allocation is fully determined at compile time and does not
 * depend on a runtime count.
 */
#define EP_POOL_BASE     (CAP_ROOT_INITIAL_BASE + (seL4_Word)SYSTEM_MAX_PDS * SLOTS_PER_PD)
#define EP_POOL_SIZE     256u

/*
 * Virtual address at which the IPC buffer is mapped in each PD's VSpace.
 * Chosen to be above any typical ELF load region (0x10_0000_0000 on AArch64).
 */
#define PD_IPC_BUF_VA    0x0000000010000000UL

#include "contracts/guest_ram_caps.h"
#include "contracts/guest_paging_caps.h"
#include "contracts/guest_queue_caps.h"
#include "contracts/guest_graphics_caps.h"
#include "contracts/guest_scheduling_caps.h"
#if defined(AGENTOS_RECEIVER_GUEST10) || defined(AGENTOS_SOURCE_REFILLS)
AOS_RECEIVER_SCHEDULE_RECORD(1u);
#endif
#include "contracts/guest_gic_caps.h"
_Static_assert(VMM_GUEST_PRIORITY == AOS_GUEST_SCHED_PRIORITY &&
               VMM_SC_BUDGET_US == AOS_GUEST_SCHED_BUDGET_US &&
               VMM_SC_PERIOD_US == AOS_GUEST_SCHED_PERIOD_US,
               "root and runtime guest scheduling policy must agree");
_Static_assert(AOS_GUEST_SCHED_EXCHANGE_CAP >= AOS_GUEST_GRAPHICS_POOL_BASE + AOS_GUEST_GRAPHICS_POOL_COUNT &&
               AOS_GUEST_SCHED_EXCHANGE_CAP < AOS_GUEST_RAM_POOL_BASE,
               "scheduling exchange must not overlap guest pool caps");
#if defined(__aarch64__) && defined(CONFIG_KERNEL_MCS)
static seL4_CPtr g_guest_sched_exchange[AOS_GUEST_SCHED_CLIENTS];
static seL4_CPtr g_guest_sched_control[AOS_GUEST_SCHED_CLIENTS];
static seL4_CPtr g_guest_gic_mapping[AOS_GUEST_SCHED_CLIENTS];
#endif
_Static_assert(AOS_GUEST_GRAPHICS_POOL_BASE > AOS_GUEST_QUEUE_TEST_COPY &&
               AOS_GUEST_GRAPHICS_POOL_BASE + AOS_GUEST_GRAPHICS_POOL_COUNT <= AOS_GUEST_RAM_POOL_BASE,
               "graphics pool caps must not overlap queue test slots or RAM pools");
#ifdef AGENTOS_GUEST_GRAPHICS
static seL4_CPtr g_guest_graphics_pools[2][AOS_GUEST_GRAPHICS_POOL_COUNT];
_Static_assert(AOS_FB_ARENA_BYTES ==
               AOS_GUEST_GRAPHICS_ARENA_FRAMES * AOS_FB_CLIENT_STRIDE,
               "private graphics pools must cover exactly one guest arena");
#endif
_Static_assert(AOS_GUEST_QUEUE_POOL_BASE > AOS_GUEST_ASID_POOL_CAP &&
               AOS_GUEST_QUEUE_POOL_BASE + AOS_GUEST_QUEUE_POOL_COUNT <= AOS_GUEST_QUEUE_TEST_FRAME &&
               AOS_GUEST_QUEUE_TEST_COPY < AOS_GUEST_RAM_POOL_BASE,
               "guest queue pool and test slots must not overlap other grants");
#if defined(__aarch64__) || (defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET))
static seL4_CPtr g_guest_queue_pools[2][AOS_GUEST_QUEUE_POOL_COUNT];

static seL4_Error allocate_private_guest_frame(seL4_CPtr *pool, seL4_CPtr *frame)
{
    seL4_Error err = ut_alloc_cap(seL4_UntypedObject, seL4_ARCH_LargePageBits, pool);
    if (err != seL4_NoError) return err;
    *frame = ut_alloc_slot();
    if (*frame == seL4_CapNull) return seL4_NotEnoughMemory;
    return seL4_Untyped_Retype(*pool, seL4_ARCH_LargePageObject, 0u,
        seL4_CapInitThreadCNode, 0u, 0u, *frame, 1u);
}
#endif

static seL4_Error allocate_guest_queue_frame(unsigned kind, unsigned client,
                                            seL4_CPtr *frame)
{
#if defined(__aarch64__) || (defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET))
    _Static_assert(seL4_ARCH_LargePageBits == AOS_GUEST_QUEUE_POOL_BITS,
                   "one large queue frame per private pool");
    if (kind >= AOS_GUEST_QUEUE_POOL_COUNT) return seL4_InvalidArgument;
    if (client < 2u) {
        return allocate_private_guest_frame(&g_guest_queue_pools[client][kind], frame);
    }
#else
    (void)kind;
    (void)client;
#endif
    return ut_alloc_cap(seL4_ARCH_LargePageObject, 0u, frame);
}

static seL4_Error allocate_guest_graphics_frame(unsigned client, unsigned index,
                                                seL4_CPtr *frame)
{
#if (defined(__aarch64__) || (defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET))) && \
    defined(AGENTOS_GUEST_GRAPHICS)
    _Static_assert(seL4_ARCH_LargePageBits == AOS_GUEST_GRAPHICS_POOL_BITS,
                   "one large graphics frame per private pool");
    if (index >= AOS_GUEST_GRAPHICS_POOL_COUNT) return seL4_InvalidArgument;
    if (client < 2u)
        return allocate_private_guest_frame(&g_guest_graphics_pools[client][index], frame);
#endif
    return ut_alloc_cap(seL4_ARCH_LargePageObject, 0u, frame);
}

#define AOS_MAX_GUEST_RAM_REGIONS 4u
#define AOS_MAX_GUEST_LARGE_FRAMES AOS_GUEST_RAM_MAX_FRAMES

typedef struct guest_ram_reservation {
    uint32_t pd_index;
    uint8_t mr_index;
    uint16_t frame_count;
    uint16_t first_frame;
} guest_ram_reservation_t;

static seL4_CPtr g_guest_large_frames[AOS_MAX_GUEST_LARGE_FRAMES];
static seL4_CPtr g_guest_ram_pools[AOS_MAX_GUEST_LARGE_FRAMES];
static seL4_CPtr g_guest_large_frame_aliases[AOS_MAX_GUEST_LARGE_FRAMES];
static guest_ram_reservation_t
    g_guest_ram_reservations[AOS_MAX_GUEST_RAM_REGIONS];
static uint32_t g_guest_ram_reservation_count;

/* ut_alloc_init, ut_free_slot_base, ut_advance_slot_cursor are in ut_alloc.h */

/* ── ELF lookup helpers ───────────────────────────────────────────────────── */

/*
 * AGENTOS_HAS_PD_BUNDLE — compile-time predicate for "this architecture
 * embeds a .pd_bundle/.pd_manifest section at all", mirroring exactly the
 * `ifneq ($(filter $(ARCH),aarch64 x86_64 riscv64),)` condition in
 * kernel/agentos-root-task/Makefile that decides whether PD_BUNDLE_OBJ /
 * PD_MANIFEST_OBJ get linked in. This is a per-architecture compile-time
 * fact, not anything settable by a build flag, env var, or attacker/
 * operator input — it exists so the boot manifest gate below can be an
 * ASSERTION ("this arch must have a non-empty bundle+manifest, full stop")
 * rather than inferring the same thing from bundle_size() == 0, which would
 * silently degrade from "refuse boot" to "skip verification" if a future
 * change ever made bundle_size() able to legitimately read 0 here (e.g. a
 * new PD-loading path on these architectures).
 */
#if defined(__aarch64__) || defined(__x86_64__) || defined(__riscv)
#define AGENTOS_HAS_PD_BUNDLE 1
#else
#define AGENTOS_HAS_PD_BUNDLE 0
#endif

/*
 * Embedded PD bundle — linked into root_task.elf by the build system.
 *
 * tools/ld/root_task.ld places a .pd_bundle section with linker symbols
 * __pd_bundle_start / __pd_bundle_end.  xtask gen-pd-bundle writes the
 * bundle data (agentos_img_hdr_t + PD entry table + PD ELFs) and objcopy
 * inserts it into the section before the final image is assembled.
 *
 * On non-AArch64 builds (where root_task.ld is not used) or when the
 * section is empty, __pd_bundle_start == __pd_bundle_end and the bundle
 * path is skipped.
 */
extern const uint8_t __pd_bundle_start[];
extern const uint8_t __pd_bundle_end[];

/*
 * Signed boot manifest (T3 image verification) — placed by the same build
 * mechanism as .pd_bundle above (tools/ld/root_task.ld / tools/ld/agentos.ld,
 * kernel/agentos-root-task/Makefile).  Structural format is boot_manifest.h;
 * see boot_verify_manifest() below for the signature check and
 * boot_verify_pd_digest() for the per-PD hash check done immediately before
 * each PD is spawned.  On RISC-V (no embedded bundle at all) this section is
 * zero-size, exactly like __pd_bundle_start/__pd_bundle_end — the manifest
 * gate is only engaged when a bundle is actually present (bundle_size() > 0).
 */
extern const uint8_t __pd_manifest_start[];
extern const uint8_t __pd_manifest_end[];

/* agentos.img header/entry types for the embedded bundle */
#define AGENTOS_IMAGE_MAGIC_BUNDLE  UINT64_C(0x4147454E544F5300)

typedef struct {
    uint64_t magic;
    uint32_t version;
    uint32_t num_pds;
    uint32_t kernel_off;
    uint32_t kernel_len;
    uint32_t root_off;
    uint32_t root_len;
    uint32_t pd_table_off;
    uint8_t  _pad[28];
} __attribute__((packed)) agentos_bundle_hdr_t;

typedef struct {
    char     name[48];
    uint32_t elf_off;
    uint32_t elf_len;
    uint8_t  priority;
    uint8_t  _pad[7];
} __attribute__((packed)) agentos_bundle_pd_entry_t;

/*
 * bundle_name_match — compare a NUL-terminated elf_path against the
 * fixed-width (48-byte) name field of an agentos_bundle_pd_entry_t.
 *
 * The bundle stores bare stem names (e.g. "controller"); the system
 * descriptor uses ".elf"-suffixed paths (e.g. "controller.elf").  Strip
 * any trailing ".elf" from elf_path before comparing.
 */
static uint32_t bundle_name_match(const char *elf_path, const char name[48])
{
    /* Compute path length and optionally strip ".elf" suffix */
    uint32_t path_len = 0u;
    while (path_len < 48u && elf_path[path_len] != '\0') {
        path_len++;
    }
    if (path_len >= 4u &&
        elf_path[path_len - 4u] == '.' &&
        elf_path[path_len - 3u] == 'e' &&
        elf_path[path_len - 2u] == 'l' &&
        elf_path[path_len - 1u] == 'f') {
        path_len -= 4u;
    }

    uint32_t i = 0u;
    while (i < path_len && i < 48u) {
        if (elf_path[i] != name[i]) {
            return 0u;
        }
        i++;
    }
    /* Match: elf_path stem exhausted and bundle name terminated at same pos */
    return (i == path_len && name[i] == '\0') ? 1u : 0u;
}

/*
 * bundle_size — return the byte length of the embedded PD bundle.
 *
 * Uses pointer subtraction rather than a direct comparison so the compiler
 * does not emit a -Wtautological-compare warning when the linker symbols
 * happen to be equal (empty section).
 */
static seL4_Word bundle_size(void)
{
    /* Cast to uintptr_t to perform arithmetic without array-comparison UB */
    uintptr_t start = (uintptr_t)__pd_bundle_start;
    uintptr_t end   = (uintptr_t)__pd_bundle_end;
    return (end > start) ? (seL4_Word)(end - start) : 0u;
}

/*
 * boot_find_elf_in_bundle — search the embedded .pd_bundle section.
 *
 * Returns a pointer to the ELF data on success, NULL if not found or if
 * the bundle is absent / malformed.
 */
static const void *boot_find_elf_in_bundle(const char *elf_path)
{
    if (bundle_size() < sizeof(agentos_bundle_hdr_t)) {
        return (const void *)0;
    }

    const uint8_t *bundle = __pd_bundle_start;
    const agentos_bundle_hdr_t *hdr = (const agentos_bundle_hdr_t *)bundle;

    if (hdr->magic != AGENTOS_IMAGE_MAGIC_BUNDLE) {
        return (const void *)0;
    }

    const agentos_bundle_pd_entry_t *table =
        (const agentos_bundle_pd_entry_t *)(bundle + hdr->pd_table_off);

    for (uint32_t i = 0u; i < hdr->num_pds; i++) {
        if (bundle_name_match(elf_path, table[i].name)) {
            return (const void *)(bundle + table[i].elf_off);
        }
    }

    return (const void *)0;
}

/*
 * boot_find_elf — locate an embedded ELF image.
 *
 * Search order:
 *   1. Embedded .pd_bundle section (AArch64: PD ELFs baked into root_task.elf)
 *   2. seL4 extra BootInfo region (legacy / non-AArch64 path)
 *
 * Returns a pointer to the start of the ELF data on success, or NULL if
 * no matching chunk is found.  pd_vspace_load_elf handles NULL gracefully
 * by returning an error.
 */
static const void *boot_find_elf(const seL4_BootInfo *bi, const char *elf_path)
{
    /* 1. Try embedded PD bundle */
    const void *from_bundle = boot_find_elf_in_bundle(elf_path);
    if (from_bundle) {
        return from_bundle;
    }

    /* 2. Fall back to seL4 extra BootInfo scan */
    if (!bi || !elf_path || bi->extraLen == 0u) {
        return (const void *)0;
    }

    /*
     * The extra BootInfo data begins at the first address past the
     * BootInfo frame.  The canonical BootInfo frame size is one page
     * (4096 bytes) on all supported architectures.
     */
    const uint8_t *p   = (const uint8_t *)bi + 4096u;
    const uint8_t *end = p + bi->extraLen;

    while (p + sizeof(seL4_BootInfoHeader) <= end) {
        const seL4_BootInfoHeader *hdr = (const seL4_BootInfoHeader *)p;

        if (hdr->len < sizeof(seL4_BootInfoHeader)) {
            break;  /* malformed chunk — stop scanning */
        }

        if (hdr->id == AGENTOS_BOOTINFO_HEADER_ELF &&
            hdr->len >= sizeof(seL4_BootInfoHeader) + sizeof(agentos_elf_region_t)) {

            const agentos_elf_region_t *er =
                (const agentos_elf_region_t *)(p + sizeof(seL4_BootInfoHeader));

            /* Compare PD name (NUL-terminated, bounded) */
            uint32_t match = 1u;
            uint32_t j     = 0u;
            while (j < sizeof(er->pd_name) && (elf_path[j] != '\0' || er->pd_name[j] != '\0')) {
                if (elf_path[j] != er->pd_name[j]) {
                    match = 0u;
                    break;
                }
                j++;
            }

            if (match) {
                /*
                 * ELF data starts immediately after the agentos_elf_region_t
                 * descriptor.  The elf_offset field provides an additional
                 * displacement from the start of the extra BI region for
                 * loaders that place all blobs in a contiguous area.
                 */
                return (const void *)((const uint8_t *)bi + 4096u + er->elf_offset);
            }
        }

        /* Advance to next chunk (round up to word alignment) */
        seL4_Word next = (hdr->len + (seL4_Word)(sizeof(seL4_Word) - 1u)) &
                         ~(seL4_Word)(sizeof(seL4_Word) - 1u);
        p += next;
    }

    return (const void *)0;
}

/*
 * boot_elf_size_in_bundle — return the ELF size from the embedded PD bundle.
 *
 * Returns 0 if the bundle is absent or the PD is not found.
 */
static seL4_Word boot_elf_size_in_bundle(const char *elf_path)
{
    if (bundle_size() < sizeof(agentos_bundle_hdr_t)) {
        return 0u;
    }

    const uint8_t *bundle = __pd_bundle_start;
    const agentos_bundle_hdr_t *hdr = (const agentos_bundle_hdr_t *)bundle;

    if (hdr->magic != AGENTOS_IMAGE_MAGIC_BUNDLE) {
        return 0u;
    }

    const agentos_bundle_pd_entry_t *table =
        (const agentos_bundle_pd_entry_t *)(bundle + hdr->pd_table_off);

    for (uint32_t i = 0u; i < hdr->num_pds; i++) {
        if (bundle_name_match(elf_path, table[i].name)) {
            return (seL4_Word)table[i].elf_len;
        }
    }

    return 0u;
}

/*
 * boot_elf_size — return the ELF image size for a named PD.
 *
 * Checks the embedded bundle first, then the seL4 extra BootInfo region.
 * Returns 0 if the PD is not found.
 */
static seL4_Word boot_elf_size(const seL4_BootInfo *bi, const char *elf_path)
{
    /* 1. Try embedded PD bundle */
    seL4_Word sz = boot_elf_size_in_bundle(elf_path);
    if (sz != 0u) {
        return sz;
    }

    /* 2. Fall back to seL4 extra BootInfo scan */
    if (!bi || !elf_path || bi->extraLen == 0u) {
        return 0u;
    }

    const uint8_t *p   = (const uint8_t *)bi + 4096u;
    const uint8_t *end = p + bi->extraLen;

    while (p + sizeof(seL4_BootInfoHeader) <= end) {
        const seL4_BootInfoHeader *hdr = (const seL4_BootInfoHeader *)p;

        if (hdr->len < sizeof(seL4_BootInfoHeader)) {
            break;
        }

        if (hdr->id == AGENTOS_BOOTINFO_HEADER_ELF &&
            hdr->len >= sizeof(seL4_BootInfoHeader) + sizeof(agentos_elf_region_t)) {

            const agentos_elf_region_t *er =
                (const agentos_elf_region_t *)(p + sizeof(seL4_BootInfoHeader));

            uint32_t match = 1u;
            uint32_t j     = 0u;
            while (j < sizeof(er->pd_name) && (elf_path[j] != '\0' || er->pd_name[j] != '\0')) {
                if (elf_path[j] != er->pd_name[j]) {
                    match = 0u;
                    break;
                }
                j++;
            }

            if (match) {
                return er->elf_size;
            }
        }

        seL4_Word next = (hdr->len + (seL4_Word)(sizeof(seL4_Word) - 1u)) &
                         ~(seL4_Word)(sizeof(seL4_Word) - 1u);
        p += next;
    }

    return 0u;
}

/* ── Trust anchor tier (T10) ───────────────────────────────────────────────
 *
 * Generalises T3's single always-gating compiled-in key into three tiers
 * (see kernel/agentos-root-task/include/contracts/trust_anchor.h and
 * libs/pd-support/trust_anchor.c for the model and gating policy this
 * state is validated against): AOS_ANCHOR_VENDOR / AOS_ANCHOR_MOK gate
 * boot on a manifest or digest mismatch, same as T3 did unconditionally.
 * AOS_ANCHOR_NONE (development) does NOT gate -- but per the brief, it
 * must STILL run every check and report every mismatch; see
 * boot_verify_manifest() and the per-PD digest call site in Step 4d.5
 * below, both of which separate "did this check pass" from "does this
 * tier halt boot on failure" (aos_anchor_gates_boot()), rather than
 * skipping the check outright under AOS_ANCHOR_NONE. That skip-the-check
 * shape is exactly services/legacy-pds/verify.c's VIBE_VERIFY_MODE
 * anti-pattern this design exists to avoid.
 *
 * AOS_ANCHOR_HARDWARE has no key source yet (OTP/firmware TPM) and is not
 * reachable from build-time tier selection (xtask/src/boot_manifest.rs);
 * the contract's gating policy already treats it as non-gating like NONE,
 * so if a future hardware key source ever sets this tier the code below
 * needs no change.
 */
static aos_anchor_state_t g_trust_anchor_state;

static void dbg_puts(const char *s);
static void dbg_hex(seL4_Word v);

/*
 * boot_init_trust_anchor — build this image's compiled-in trust anchor
 * state from the GENERATED boot_manifest_pubkey.h macros (AOS_BOOT_
 * TRUST_ANCHOR_TIER / _VENDOR_PUBKEY / _VENDOR_PRESENT / _MOK_PUBKEY /
 * _MOK_PRESENT — see xtask/src/boot_manifest.rs::render_pubkey_header)
 * and validate it. Called as early as possible — before any PD exists and
 * before the AArch64/RISC-V UART is mapped, so on those two boards any
 * diagnostic here is silently dropped exactly like every other
 * pre-step-3.5 dbg_puts call in this file (on x86_64 COM1 is already live;
 * see the Returns paragraph below) — so a build-time tier-selection bug
 * refuses to spawn any PD as early as this code can possibly check for it.
 * See boot_announce_trust_anchor() below for the UNMISSABLE banner, which
 * is printed on every board once the console is up.
 *
 * A validation failure here means the build-time tier selection
 * (xtask/src/boot_manifest.rs::select_anchor, which is strictest-first and
 * refuses to build a key-less, non-opted-in image) produced a state this
 * runtime contract considers incoherent -- e.g. a gating tier compiled in
 * with its key absent. That should be impossible by construction, but this
 * is exactly the kind of bug whose failure mode must be fail-closed, not
 * fail-open: refuse to spawn any PD rather than guess a tier.
 *
 * Returns 1 if the compiled-in state is valid (safe to consult
 * aos_anchor_gates_boot() elsewhere), 0 otherwise. The caller
 * (root_task_main) returns immediately on a 0 here. Whether that refusal is
 * AUDIBLE is per-architecture and follows entirely from when the console
 * becomes live:
 *
 *   - x86_64: AUDIBLE. Step 0a's platform_debug_init() has already issued
 *     the COM1 I/O port cap, so the dbg_puts() below reaches the serial
 *     line and the refusal is a printed, positive event.
 *   - AArch64 / RISC-V: SILENT. Their UARTs are device untypeds that have
 *     to be retyped into a frame and mapped into the root task's VSpace,
 *     which is Step 3.5, far later than this. A genuinely incoherent
 *     compiled-in anchor state manifests on those boards as a SILENT HANG
 *     at Step 0b, not a printed refusal. That is the documented trade of
 *     calling this as early as possible (see above) rather than deferring
 *     validation until the UART is live, where the refusal would be printed
 *     but a few more boot steps would already have run first.
 *
 * xtask's --trust-anchor-probe 4 asserts the positive marker on x86_64 and
 * falls back to the weaker loader-marker-plus-sustained-absence shape on the
 * other two boards; see verify_trust_anchor_probe() for exactly what each
 * one establishes.
 */
#if !AGENTOS_HAS_PD_BUNDLE
/*
 * Bundle-less architectures: there is no PD bundle, no manifest, and
 * therefore no trust anchor, so the generated boot_manifest_pubkey.h would
 * carry no tier or key macros.
 *
 * NO ARCHITECTURE IN THIS TREE TAKES THIS ARM. T10 wrote it for RISC-V,
 * whose PDs were then believed to load via the seL4 extra-BootInfo path;
 * they did not load at all (that path has no producer), and the arch-parity
 * work gave RISC-V the same signed bundle AArch64 and x86_64 use. This arm
 * is kept only so that a genuinely bundle-less future target reports
 * AOS_ANCHOR_UNVERIFIED instead of naming a tier it does not run. If you
 * find yourself compiling this, update docs/TCB.md's
 * "Protection-domain image verification" section in the same change -- it
 * currently states there is no such architecture.
 *
 * The state is filled with AOS_ANCHOR_UNVERIFIED so that every consumer
 * that reports it -- the boot banner below and the inspect snapshot --
 * says "no tier runs here" rather than naming one. Note what is NOT done:
 * aos_anchor_validate() is not called, because AOS_ANCHOR_UNVERIFIED is
 * deliberately not a valid anchor state and validating it would refuse a
 * boot that is legitimately unverified on this architecture. Nothing on
 * this path consults aos_anchor_gates_boot() either; if anything ever
 * did, it would get "gating" from the fail-closed default.
 */
static int boot_init_trust_anchor(void)
{
    g_trust_anchor_state.version        = AOS_ANCHOR_VERSION;
    g_trust_anchor_state.tier           = AOS_ANCHOR_UNVERIFIED;
    g_trust_anchor_state.vendor.present = 0u;
    g_trust_anchor_state.mok.present    = 0u;
    return 1;
}
#else
static int boot_init_trust_anchor(void)
{
    g_trust_anchor_state.version = AOS_ANCHOR_VERSION;
    g_trust_anchor_state.tier    = AOS_BOOT_TRUST_ANCHOR_TIER;

    g_trust_anchor_state.vendor.present = AOS_BOOT_MANIFEST_VENDOR_PRESENT;
    __builtin_memcpy(g_trust_anchor_state.vendor.pubkey, AOS_BOOT_MANIFEST_VENDOR_PUBKEY,
                      sizeof(g_trust_anchor_state.vendor.pubkey));

    g_trust_anchor_state.mok.present = AOS_BOOT_MANIFEST_MOK_PRESENT;
    __builtin_memcpy(g_trust_anchor_state.mok.pubkey, AOS_BOOT_MANIFEST_MOK_PUBKEY,
                      sizeof(g_trust_anchor_state.mok.pubkey));

    int vrc = aos_anchor_validate(&g_trust_anchor_state);
    if (vrc != AOS_ANCHOR_OK) {
        dbg_puts("[rt] trust anchor state INVALID (build-time tier selection bug) err=");
        dbg_hex((seL4_Word)(0 - vrc));
        dbg_puts(": refusing to start any PD\n");
        return 0;
    }

    return 1;
}
#endif /* AGENTOS_HAS_PD_BUNDLE */

/*
 * boot_announce_trust_anchor — print the UNMISSABLE trust anchor banner.
 * Assumes boot_init_trust_anchor() already succeeded. Called once the UART
 * (or x86 COM1) is live — alongside the existing "[rt] boot manifest OK"
 * line at Step 3.5, a point already proven visible in qemu-test boot logs
 * — so an operator reading the boot log, not just a running system's
 * inspect snapshot, can name the tier: vendor, machine-owner, or
 * development (not gating).
 *
 * On a bundle-less architecture it says so instead of naming a tier. The
 * banner's one job is telling an operator what THIS box enforces, so
 * printing any tier on a target that verifies nothing would be a lie in
 * precisely the place the lie does most damage. See AOS_ANCHOR_UNVERIFIED
 * in contracts/trust_anchor.h.
 */
static void boot_announce_trust_anchor(void)
{
#if !AGENTOS_HAS_PD_BUNDLE
    dbg_puts("[rt] ================================================================\n");
    dbg_puts("[rt] TRUST ANCHOR: ");
    dbg_puts(aos_anchor_tier_name(g_trust_anchor_state.tier));
    dbg_puts(" -- this target embeds no PD bundle, so PD images are NOT\n"
             "[rt]                VERIFIED here, on any tier. No digest is computed and\n"
             "[rt]                no signature is checked: PDs load via the seL4 extra\n"
             "[rt]                BootInfo path. Nothing on this box establishes image\n"
             "[rt]                integrity -- see docs/TCB.md.\n");
    dbg_puts("[rt] ================================================================\n");
#else
    dbg_puts("[rt] ================================================================\n");
    dbg_puts("[rt] TRUST ANCHOR: ");
    dbg_puts(aos_anchor_tier_name(g_trust_anchor_state.tier));
    dbg_puts(aos_anchor_gates_boot(&g_trust_anchor_state)
                 ? " -- gates boot on a manifest/digest mismatch\n"
                 : " -- does NOT gate boot on a manifest/digest MISMATCH; verification\n"
                   "[rt]                still runs and mismatches are still reported, boot\n"
                   "[rt]                proceeds regardless of a mismatch. A structurally\n"
                   "[rt]                absent or invalid manifest is still refused on every\n"
                   "[rt]                tier -- there is nothing to compute or compare without one.\n");
    dbg_puts("[rt] ================================================================\n");
#endif
}

/*
 * manifest_size — byte length of the embedded boot manifest section.
 *
 * Same pattern as bundle_size(): pointer subtraction (not a direct
 * comparison) to avoid -Wtautological-compare when the symbols coincide
 * (a zero-size section; no architecture in this tree produces one today,
 * but the linker scripts still define the symbols unconditionally).
 */
static seL4_Word manifest_size(void)
{
    uintptr_t start = (uintptr_t)__pd_manifest_start;
    uintptr_t end   = (uintptr_t)__pd_manifest_end;
    return (end > start) ? (seL4_Word)(end - start) : 0u;
}

/*
 * boot_verify_manifest — validate the embedded boot manifest's STRUCTURE
 * and, separately, its Ed25519 signature against whichever of the
 * compiled-in vendor/MOK keys are present, before any PD is spawned.
 *
 * This is the gate described in docs/superpowers/plans/
 * 2026-10-03-t3-image-verification.md Task 2, generalised by T10: a
 * missing or truncated manifest is an unconditional REFUSAL regardless of
 * trust anchor tier (there is nothing to compute or compare without a
 * structurally valid manifest, so AOS_ANCHOR_NONE's "verify without
 * gating" promise has nothing to apply to). There is no flag, environment
 * variable, or #ifdef that bypasses this function or its caller — the only
 * way to avoid it is to not have an embedded PD bundle at all (see the
 * bundle_size() gate at the call site), in which case there is no
 * bundle-sourced PD to protect in the first place. All three architectures
 * this tree builds have one, so no build avoids it.
 *
 * A SIGNATURE failure (manifest parses fine, but doesn't verify against
 * any present key) is different: it IS subject to the trust anchor's
 * gating policy. Under AOS_ANCHOR_VENDOR/MOK this still refuses boot,
 * identical to T3's original unconditional behavior. Under
 * AOS_ANCHOR_NONE there is deliberately no key compiled in to check
 * against (see boot_init_trust_anchor()), so this is reported and NOT
 * fatal — the manifest's STRUCTURE is still valid, so the caller may
 * proceed to per-PD digest checks below, which are where AOS_ANCHOR_NONE's
 * "digests are still computed and mismatches still reported" promise is
 * actually kept.
 *
 * Returns 1 if the manifest is structurally valid (regardless of whether
 * its signature verified) — safe to use for the per-PD digest checks in
 * boot_verify_pd_digest(). Returns 0 only on a structural failure, having
 * already printed a `[rt]` diagnostic naming the reason; the caller MUST
 * NOT spawn any PD in that case, for every trust anchor tier.
 */
#ifdef AGENTOS_PC99_MARKER
static bool pc99_signature_verified;
#endif
#if !AGENTOS_HAS_PD_BUNDLE
/*
 * Bundle-less architectures have no manifest and no compiled-in keys, so
 * there is nothing for this function to check. Its one caller is guarded
 * by `bundle_size() > 0`, which is never true here. Like the
 * boot_init_trust_anchor() arm above, no architecture in this tree compiles
 * it -- it returns 0 (refuse) rather than 1, so if a future bundle-less
 * target ever does reach it, the result is a refused boot and not an
 * unverified spawn.
 */
static int boot_verify_manifest(void)
{
    dbg_puts("[rt] boot manifest check reached on a target with no PD bundle:"
             " refusing to start any PD\n");
    return 0;
}
#else
static int boot_verify_manifest(void)
{
    seL4_Word mlen = manifest_size();

    if (mlen == 0u) {
        dbg_puts("[rt] boot manifest ABSENT: refusing to start any PD\n");
        return 0;
    }

    int vrc = aos_boot_manifest_validate(__pd_manifest_start, (uint32_t)mlen);
    if (vrc != AOS_BOOT_MANIFEST_OK) {
        dbg_puts("[rt] boot manifest INVALID (structural) err=");
        dbg_hex((seL4_Word)(0 - vrc));
        dbg_puts(": refusing to start any PD\n");
        return 0;
    }

    /* The signature covers everything preceding it: header + entries. */
    seL4_Word sig_off = mlen - (seL4_Word)AOS_BOOT_MANIFEST_SIG_LEN;
    const uint8_t *sig = __pd_manifest_start + sig_off;

    /* Either compiled-in key verifying is sufficient: a signature matching
     * the vendor key OR the MOK passes. A MOK-only machine (vendor.present
     * == 0) simply has no vendor key to try -- see trust_anchor.h for why
     * the vendor key is optional under AOS_ANCHOR_MOK. */
    int sig_ok = 0;
    if (g_trust_anchor_state.vendor.present &&
        ed25519_verify(sig, __pd_manifest_start, (uint32_t)sig_off,
                        AOS_BOOT_MANIFEST_VENDOR_PUBKEY) == 0) {
        sig_ok = 1;
    }
    if (!sig_ok && g_trust_anchor_state.mok.present &&
        ed25519_verify(sig, __pd_manifest_start, (uint32_t)sig_off,
                        AOS_BOOT_MANIFEST_MOK_PUBKEY) == 0) {
        sig_ok = 1;
    }

    if (sig_ok) {
#ifdef AGENTOS_PC99_MARKER
        pc99_signature_verified = true;
#endif
        dbg_puts("[rt] boot manifest OK: signature verified\n");
    } else if (aos_anchor_gates_boot(&g_trust_anchor_state)) {
        dbg_puts("[rt] boot manifest SIGNATURE INVALID: refusing to start any PD\n");
        return 0;
    } else {
        dbg_puts("[rt] boot manifest signature NOT verified under the ");
        dbg_puts(aos_anchor_tier_name(g_trust_anchor_state.tier));
        dbg_puts(" trust anchor (no gating key to check against) -- continuing;\n"
                 "[rt] per-PD ELF digests are still computed and compared below\n");
    }

#if defined(AOS_BOOT_MANIFEST_DEV_SIGNED) && AOS_BOOT_MANIFEST_DEV_SIGNED
    /*
     * AOS_BOOT_MANIFEST_DEV_SIGNED is defined by the GENERATED
     * boot_manifest_pubkey.h (xtask/src/boot_manifest.rs
     * render_pubkey_header()) whenever the key that actually SIGNED this
     * build's manifest is the well-known in-tree development key. This is
     * DISTINCT from the trust anchor tier banner printed in
     * boot_announce_trust_anchor() above: a VENDOR- or MOK-tier build can
     * still be dev-signed and must announce that too, not just whichever
     * tier it compiled as. The build-time stderr warning
     * (cmd_gen_pd_bundle.rs) is gone by the time anyone is looking at a
     * running system; this is the on-system, unmissable equivalent.
     */
    dbg_puts("[rt] WARNING: DEVELOPMENT-signed image (dev key, not for production use)\n");
#endif
    return 1;
}
#endif /* AGENTOS_HAS_PD_BUNDLE */

/*
 * boot_verify_pd_digest — check one PD's ELF bytes against the manifest
 * immediately before it is spawned.
 *
 * `elf_data`/`elf_size` MUST be exactly the bytes and length about to be
 * passed to pd_vspace_load_elf() for this PD — i.e. [elf_off, elf_off +
 * elf_len) inside the embedded bundle, read by the loader itself.  Hashing
 * anything else (a different offset basis, a copy made earlier, padding)
 * would verify the wrong bytes while the real image goes unchecked.
 *
 * This function ALWAYS computes the digest and ALWAYS compares it —
 * unconditionally, regardless of trust anchor tier. T10's requirement is
 * that AOS_ANCHOR_NONE stops GATING, not VERIFYING: what the caller does
 * with a non-OK result (refuse boot vs. report and continue) is the
 * tier's gating policy, decided at the call site via
 * aos_anchor_gates_boot() — never by skipping this check.
 *
 * Returns one of the PD_DIGEST_* codes below; PD_DIGEST_OK on a match.
 */
enum {
    PD_DIGEST_OK        = 0,
    PD_DIGEST_NO_BYTES  = 1, /* no ELF bytes to verify */
    PD_DIGEST_NO_ENTRY  = 2, /* no boot manifest entry for this PD name */
    PD_DIGEST_MISMATCH  = 3, /* computed digest != manifest's recorded digest */
};

static int boot_verify_pd_digest(const char *pd_name, const void *elf_data, seL4_Word elf_size)
{
    if (!elf_data || elf_size == 0u) {
        return PD_DIGEST_NO_BYTES;
    }

    const aos_boot_manifest_entry_t *entry =
        aos_boot_manifest_find(__pd_manifest_start, (uint32_t)manifest_size(), pd_name);
    if (!entry) {
        return PD_DIGEST_NO_ENTRY;
    }

    uint8_t digest[32];
    sha256_mini((const uint8_t *)elf_data, (uint32_t)elf_size, digest);

    if (__builtin_memcmp(digest, entry->sha256, sizeof(digest)) != 0) {
        return PD_DIGEST_MISMATCH;
    }

    return PD_DIGEST_OK;
}

/*
 * boot_elf_in_verified_bundle — true iff `elf_data` lies entirely within
 * the mapped, manifest-verified `.pd_bundle` section.
 *
 * boot_find_elf() tries the embedded bundle first and only falls back to
 * the (unverified, legacy) seL4 extra-BootInfo scan if the bundle lookup
 * misses. On a bundle-capable, manifest-trusted boot, a PD whose ELF
 * somehow came from that fallback path instead of the bundle would bypass
 * the digest check's guarantee entirely — the manifest only covers
 * bundle-sourced bytes. This closes that gap explicitly rather than
 * relying on "nothing currently produces extra-BootInfo ELF chunks on this
 * architecture" as an unstated assumption.
 */
static int boot_elf_in_verified_bundle(const void *elf_data, seL4_Word elf_size)
{
    if (!elf_data || elf_size == 0u) {
        return 0;
    }
    uintptr_t p     = (uintptr_t)elf_data;
    uintptr_t bstart = (uintptr_t)__pd_bundle_start;
    uintptr_t bend   = (uintptr_t)__pd_bundle_end;
    uintptr_t pend;
    if (__builtin_add_overflow(p, (uintptr_t)elf_size, &pend)) {
        return 0;
    }
    return (p >= bstart) && (pend <= bend);
}

/*
 * boot_setup_irqs — bind hardware IRQ handler caps into a PD's CNode.
 *
 * Called once per PD after its CNode and TCB are created.  For each entry in
 * pd->irqs[], the root task calls seL4_IRQControl_Get, binds the handler to
 * the PD notification, and moves the cap into the PD's CNode at slot
 * (PD_IRQHANDLER_SLOT_BASE + i).  No root handler-cap alias is retained.
 *
 * The PD then references these caps by their known slot offsets:
 *   seL4_CPtr irq_cap = PD_IRQHANDLER_SLOT_BASE + i;
 *   seL4_IRQHandler_Ack(irq_cap);   // after handling the IRQ
 *
 * Parameters:
 *   pd               PD descriptor (contains irq_count and irqs[])
 *   pd_cnode         capability to the PD's own CNode (in root task's CSpace)
 *   irq_control_cap  seL4_CapIRQControl - the kernel's IRQ control capability
 *   pd_cnode_depth   radix of pd_cnode (pd->cnode_size_bits)
 *   pd_index         index of pd in the system descriptor; recorded as the
 *                     owner of each IRQ handler cap in the capability
 *                     accounting table (TCB invariant 1: one owner per
 *                     device frame and IRQ -- the authority page is what
 *                     makes that checkable).
 */
static void boot_setup_irqs(const pd_desc_t *pd,
                             seL4_CPtr        pd_cnode,
                             seL4_CPtr        irq_control_cap,
                             seL4_Word        pd_cnode_depth,
                             seL4_CPtr        notification_cap,
                             uint32_t         pd_index)
{
    for (uint8_t i = 0u; i < pd->irq_count; i++) {
        const irq_desc_t *d = &pd->irqs[i];

        /* Destination slot in the PD's own CNode */
        seL4_Word dest_slot = (seL4_Word)PD_IRQHANDLER_SLOT_BASE + (seL4_Word)i;
        seL4_Word root_irq_slot = ut_alloc_slot();
        if (root_irq_slot == seL4_CapNull) {
            dbg_puts("[rt] WARN: no slot for IRQ handler cap\n");
            continue;
        }

        seL4_Error err = seL4_IRQControl_Get(
            irq_control_cap,
            (seL4_Word)d->irq_number,
            seL4_CapInitThreadCNode,
            root_irq_slot,
            64u);
        if (err != seL4_NoError) {
            dbg_puts("[rt] WARN: IRQControl_Get failed irq=");
            dbg_hex((seL4_Word)d->irq_number);
            dbg_puts(" err=");
            dbg_hex((seL4_Word)err);
            dbg_puts("\n");
            continue;
        }

        if (notification_cap != seL4_CapNull) {
            seL4_Word badged_ntfn_slot = ut_alloc_slot();
            if (badged_ntfn_slot == seL4_CapNull) {
                dbg_puts("[rt] WARN: no slot for badged IRQ notification\n");
                (void)seL4_CNode_Delete(seL4_CapInitThreadCNode,
                                        root_irq_slot, 64u);
                continue;
            }

            err = seL4_CNode_Mint(seL4_CapInitThreadCNode,
                                  badged_ntfn_slot,
                                  64u,
                                  seL4_CapInitThreadCNode,
                                  notification_cap,
                                  64u,
                                  seL4_AllRights,
                                  (seL4_Word)d->ntfn_badge);
            if (err != seL4_NoError) {
                dbg_puts("[rt] WARN: IRQ notification mint failed irq=");
                dbg_hex((seL4_Word)d->irq_number);
                dbg_puts(" err=");
                dbg_hex((seL4_Word)err);
                dbg_puts("\n");
                (void)seL4_CNode_Delete(seL4_CapInitThreadCNode,
                                        root_irq_slot, 64u);
                continue;
            }

            err = seL4_IRQHandler_SetNotification((seL4_CPtr)root_irq_slot,
                                                  (seL4_CPtr)badged_ntfn_slot);
            if (err != seL4_NoError) {
                dbg_puts("[rt] WARN: IRQ SetNotification failed irq=");
                dbg_hex((seL4_Word)d->irq_number);
                dbg_puts(" err=");
                dbg_hex((seL4_Word)err);
                dbg_puts("\n");
                (void)seL4_CNode_Delete(seL4_CapInitThreadCNode,
                                        root_irq_slot, 64u);
                continue;
            }
        }

        /*
         * Transfer rather than copy the handler capability.  IRQControl is
         * retained by the root task as initial authority, but the resulting
         * IRQ handler cap exists only in the designated driver/VMM CSpace.
         */
        err = seL4_CNode_Move(pd_cnode,
                              dest_slot,
                              (uint8_t)pd_cnode_depth,
                              seL4_CapInitThreadCNode,
                              root_irq_slot,
                              64u);
        if (err != seL4_NoError) {
            dbg_puts("[rt] WARN: IRQ cap move failed irq=");
            dbg_hex((seL4_Word)d->irq_number);
            dbg_puts(" err=");
            dbg_hex((seL4_Word)err);
            dbg_puts("\n");
            (void)seL4_CNode_Delete(seL4_CapInitThreadCNode,
                                    root_irq_slot, 64u);
            continue;
        }

        /*
         * All failure paths above `continue`; reaching here means the
         * handler cap is live in the PD's CNode. (Earlier failures in this
         * loop are logged but do not abort boot: a missing IRQ handler cap
         * means the PD will receive seL4_InvalidCapability when it calls
         * seL4_IRQHandler_Ack(), which is recoverable.) `err` from the Move
         * above was already checked; this silences the now-unused value.
         */
        (void)err;

        /* ── Record the grant in the capability accounting table ───────── */
        /*
         * Record the IRQ handler cap against the PD it was just moved into
         * (dest_slot in pd_cnode), not against root -- root retains no alias.
         * obj_type uses the AOS_AUTHORITY_OBJTYPE_IRQ_HANDLER sentinel since
         * this cap came from seL4_IRQControl_Get, not Untyped_Retype, so it
         * has no seL4_ObjectType. name is the PD's name, matching every other
         * cap_acct_record call site, so the authority page's per-domain row
         * is always named after the domain regardless of which capability
         * happens to be recorded first for it.
         */
        cap_acct_record(seL4_CapNull, (seL4_CPtr)dest_slot,
                        AOS_AUTHORITY_OBJTYPE_IRQ_HANDLER, pd_index, pd->name);
    }
}

/* ── Direct UART output (PL011, QEMU virt AArch64) ──────────────────────── */

/*
 * PL011 UART mapped at AGENTOS_UART_VA in the root task's VSpace.
 * Initialised in root_task_main after ut_alloc_init and slot-cursor advance.
 * Before init: dbg_puts falls back to sel4_dbg_puts (no-op on release kernel).
 */
#if defined(__riscv)
/*
 * QEMU virt riscv64 has an NS16550A, not a PL011: byte-wide registers with
 * the transmit holding register at +0x00 and the line status register at
 * +0x05 (bit 5 = THR empty).  Only the physical address and the register
 * access width differ; the VSpace slot and the handover to serial_pd are
 * identical to AArch64's.
 */
#define AGENTOS_UART_PA  0x10000000UL  /* NS16550A UART0 on QEMU virt riscv64 */
#define AGENTOS_UART_VA  0x10001000UL  /* root bootstrap, then serial_pd driver VA   */
#else
#define AGENTOS_UART_PA  0x09000000UL  /* PL011 UART0 physical address on QEMU virt */
#define AGENTOS_UART_VA  0x10001000UL  /* root bootstrap, then serial_pd driver VA   */
#endif

/* QEMU virt GICv2 virtual CPU interface.
 *
 * The guest DTB exposes the GIC CPU interface at IPA 0x08010000. seL4/libvmm
 * expects the real GIC vCPU interface frame at PA 0x08040000 to be mapped at
 * that IPA in the guest execution VSpace, matching libvmm's Microkit example.
 */
#define GIC_VCPU_IF_PA   0x08040000UL
#define GIC_VCPU_IF_VA   0x08010000UL
_Static_assert(GIC_VCPU_IF_VA == AOS_GUEST_GIC_IPA,
               "initial and reconstructed guest GIC addresses must agree");

/* QEMU virt virtio-mmio transports.
 *
 * Slots are 0x200-byte windows inside the 4 KB page at 0x0A000000. Guest
 * VMMs never map this host page; cc_pd maps a copy at its private VA to drive
 * slot 2 for the host relay.
 *
 * Guest IPA 0x0A010000 (emulated virtio-net) is outside this page on purpose:
 * it must remain unmapped so accesses fault into guest_vmm.
 */
#define VIRTIO_MMIO_PAGE_PA  0x0A000000UL

/*
 * Physical address of the host block / network virtio-mmio transport the root
 * task retypes once and hands to virtio_blk and net_pd respectively.
 *
 * AArch64 virt packs 32 virtio-mmio transports into a 0x0A000000 aperture at
 * 0x200 each; QEMU virt RISC-V gives each of its eight a full 4 KiB page from
 * 0x10001000 with PLIC IRQ 1+N.  Only this choice differs: both drivers read
 * the architecture-independent AGENTOS_HOST_{BLK,NET}_MMIO_VA and never see a
 * physical address.  xtask binds the test devices to fixed virtio-mmio buses
 * on both machines so these addresses are not left to QEMU's attach order.
 */
#if defined(__riscv)
#define AOS_HOST_BLK_MMIO_PA  AGENTOS_HOST_BLK_MMIO_PA_RISCV
#define AOS_HOST_NET_MMIO_PA  AGENTOS_HOST_NET_MMIO_PA_RISCV
#else
#define AOS_HOST_BLK_MMIO_PA  AGENTOS_HOST_BLK_MMIO_PA
#define AOS_HOST_NET_MMIO_PA  AGENTOS_HOST_NET_MMIO_PA
#endif

/* VirtIO serial device for cc_pd ↔ host socket bridge.
 * QEMU flags: -device virtio-serial-device,bus=virtio-mmio-bus.2,id=vser0
 *             -device virtconsole,bus=vser0.0,chardev=cc_pd_char,name=cc.0
 * virtio-mmio-bus.2 = PA 0x0A000400, inside the first virtio-mmio page (PA 0x0A000000). */
#define SERIAL_SHMEM_VA       0x10005000UL  /* MSG_SERIAL_* transfer page in client PDs   */
#define RT_VQ_SCRATCH_VA      0x60000000UL  /* Root-task scratch VA to write startup PAs */
#define RT_BLK_SCRATCH_VA     0xA0000000UL  /* Above max embedded live-media PD bundle  */

/* UART starts in the root CSpace for bounded bootstrap output, then is moved
 * into serial_pd.  No root or non-driver copy survives that handoff. */
static seL4_CPtr g_uart_frame_cap = seL4_CapNull;
static seL4_CPtr g_serial_shmem_frame_cap = seL4_CapNull;
static seL4_CPtr g_virtio_mmio_frame_cap = seL4_CapNull;
static seL4_CPtr g_host_blk_mmio_frame_cap = seL4_CapNull;
static seL4_CPtr g_blk_shared_frame_cap = seL4_CapNull;
#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
#ifdef AGENTOS_X86_SECONDARY_BLOCK
#define X86_HOST_BLOCK_COUNT 2u
static seL4_CPtr g_x86_blk_ready;
_Static_assert(AOS_BLK_READY_SLOT > PD_CNODE_SLOT_ENTROPY_PD_EP &&
               AOS_BLK_READY_SLOT < PD_IRQHANDLER_SLOT_BASE, "block readiness slot");
#else
#define X86_HOST_BLOCK_COUNT 1u
#endif
static seL4_CPtr g_x86_blk_frames[X86_HOST_BLOCK_COUNT][AOS_VIRTIO_PCI_REGIONS];
static seL4_CPtr g_x86_net_frames[AOS_VIRTIO_PCI_REGIONS];
#ifdef AGENTOS_X86_CC_PCI
static seL4_CPtr g_x86_cc_frames[AOS_VIRTIO_PCI_REGIONS];
static cc_virtio_pci_startup_t g_x86_cc_startup;

/* Boot-only provisioning. The caller must not start CC after any failure.
 * Partial allocations remain in root; DMA is enabled only after all mappings
 * and the read-only startup record have been installed successfully. */
static bool provision_x86_cc(seL4_CPtr vspace)
{
    cc_virtio_pci_startup_t startup = g_x86_cc_startup;
    seL4_CPtr dma[3] = {0};
    uint64_t pa[3] = {0};
    const seL4_Word va[3] = {CC_VIRTIO_QUEUE_VA, CC_VIRTIO_TX_BUFFER_VA,
                              CC_VIRTIO_RX_BUFFER_VA};
    for (unsigned i = 0; i < 3u; i++) {
        if (ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &dma[i]) != seL4_NoError)
            return false;
        seL4_ARCH_Page_GetAddress_t address = seL4_ARCH_Page_GetAddress(dma[i]);
        if (address.error != seL4_NoError) return false;
        pa[i] = address.paddr;
    }
    startup.dma.queue_pa = pa[0];
    startup.dma.tx_buffer_pa = pa[1];
    startup.dma.rx_buffer_pa = pa[2];
    if (!cc_virtio_pci_startup_valid(&startup)) return false;
    for (unsigned r = 0; r < AOS_VIRTIO_PCI_REGIONS; r++) {
        seL4_CPtr copy = ut_alloc_slot();
        if (!copy || seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, 64u,
                seL4_CapInitThreadCNode, g_x86_cc_frames[r], 64u, seL4_AllRights) != seL4_NoError ||
            pd_vspace_map_uncached_device_frame(vspace, copy,
                CC_VIRTIO_PCI_VA + r * CC_VIRTIO_PAGE_BYTES) != seL4_NoError)
            return false;
    }
    for (unsigned i = 0; i < 3u; i++)
        if (pd_vspace_map_device_frame(vspace, dma[i], va[i]) != seL4_NoError)
            return false;
    seL4_CPtr frame = 0;
    if (ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &frame) != seL4_NoError ||
        pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, frame,
                                   RT_VQ_SCRATCH_VA) != seL4_NoError) return false;
    *(volatile cc_virtio_pci_startup_t *)RT_VQ_SCRATCH_VA = startup;
    AGENTOS_MEMORY_FENCE();
    if (seL4_ARCH_Page_Unmap(frame) != seL4_NoError) return false;
    seL4_CPtr reader = ut_alloc_slot();
    if (!reader || seL4_CNode_Copy(seL4_CapInitThreadCNode, reader, 64u,
            seL4_CapInitThreadCNode, frame, 64u,
            seL4_CapRights_new(0, 0, 1, 0)) != seL4_NoError ||
        pd_vspace_map_device_frame(vspace, reader, CC_VIRTIO_STARTUP_VA) != seL4_NoError)
        return false;
    return aos_x86_host_pci_enable(AOS_X86_HOST_CONSOLE);
}
#endif
#endif

static seL4_Error allocate_block_dma(const aos_blk_pci_set_t *pci)
{
    _Static_assert(AGENTOS_BLK_SHARED_SIZE == (1UL << seL4_ARCH_LargePageBits),
                   "host block DMA layout must match the SDK large frame");
    seL4_Error err = ut_alloc_cap(seL4_ARCH_LargePageObject, 0u, &g_blk_shared_frame_cap);
    if (err != seL4_NoError) return err;
    seL4_ARCH_Page_GetAddress_t address = seL4_ARCH_Page_GetAddress(g_blk_shared_frame_cap);
    if (address.error != seL4_NoError) return address.error;
    err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace,
                                     g_blk_shared_frame_cap, RT_BLK_SCRATCH_VA);
    if (err != seL4_NoError) return err;
    agentos_blk_shared_meta_t *meta = (agentos_blk_shared_meta_t *)RT_BLK_SCRATCH_VA;
    *meta = (agentos_blk_shared_meta_t){
        .magic = AGENTOS_BLK_SHARED_MAGIC, .version = pci ? 3u : 1u,
        .paddr = address.paddr, .size = AGENTOS_BLK_SHARED_SIZE,
    };
    if (pci) *(aos_blk_pci_set_t *)(RT_BLK_SCRATCH_VA + AOS_BLK_PCI_INFO_OFF) = *pci;
    AGENTOS_MEMORY_FENCE();
    return seL4_ARCH_Page_Unmap(g_blk_shared_frame_cap);
}
/* Shared sDDF block region: guest request/response queues and data cells,
 * mapped wholly into blk_virt, with one client frame mapped into each VMM. */
static seL4_CPtr g_blk_virt_frame_caps[AOS_BLK_SHMEM_FRAMES];
static seL4_CPtr g_serial_virt_frames[AOS_SERIAL_FRAMES];
static seL4_CPtr g_pd_notifications[SYSTEM_MAX_PDS];
#if defined(__x86_64__) && defined(AGENTOS_X86_VTX)
static seL4_CPtr g_x86_vtx_proof_endpoint = seL4_CapNull;
#ifdef AGENTOS_X86_FIRMWARE_RESET
#include <platform/x86_runner_ownership.h>
static aos_x86_runner_owner_t g_x86_runner_owners[] = {
    {.coordinator = SVC_ID_GUEST_VMM_PRIMARY,
     .service = {SVC_ID_X86_RUNNER, SVC_ID_X86_AP_RUNNER}},
    {.coordinator = SVC_ID_GUEST_VMM_SECONDARY,
     .service = {SVC_ID_X86_SECONDARY_RUNNER, SVC_ID_X86_SECONDARY_AP_RUNNER}},
};
#define X86_RUNNER_OWNER_COUNT (sizeof(g_x86_runner_owners) / sizeof(g_x86_runner_owners[0]))
#endif
#endif
#ifdef AGENTOS_LOG_RINGS
static seL4_CPtr g_log_frames[AOS_LOG_CLIENTS];
static aos_log_config_t g_log_config;

static seL4_Error map_frame_copy(seL4_CPtr vspace, seL4_CPtr frame,
                              seL4_Word va, int writable)
{
    seL4_CPtr copy = ut_alloc_slot();
    if (!copy) return seL4_NotEnoughMemory;
    seL4_Error err = seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, 64u,
        seL4_CapInitThreadCNode, frame, 64u, seL4_CapRights_new(0, 0, 1, writable));
    if (err) return err;
    return pd_vspace_map_device_frame(vspace, copy, va);
}

static seL4_Error provision_log_config(const pd_desc_t *pd, uint32_t index,
                                       seL4_CPtr vspace, seL4_CPtr cnode,
                                       uint32_t drain_index)
{
    uint32_t role = pd->self_svc_id == SVC_ID_LOG_DRAIN ? AOS_LOG_SERVER :
        g_log_config.clients[index].enabled ? AOS_LOG_CLIENT : AOS_LOG_DISABLED;
    seL4_Error err;
    if (role == AOS_LOG_CLIENT) {
        err = map_frame_copy(vspace, g_log_frames[index], AOS_LOG_CLIENT_VA, 1);
        if (err) return err;
        err = seL4_CNode_Mint(cnode, AOS_LOG_NOTIFY_CAP, pd->cnode_size_bits,
            seL4_CapInitThreadCNode, g_pd_notifications[drain_index], 64u,
            seL4_CapRights_new(0, 0, 0, 1), AOS_LOG_WAKE);
        if (err) return err;
    } else if (role == AOS_LOG_SERVER) {
        for (uint32_t i = 0; i < g_log_config.count; i++) {
            if (!g_log_frames[i]) continue;
            err = map_frame_copy(vspace, g_log_frames[i],
                AOS_LOG_SERVER_VA + i * AOS_LOG_PAGE, 1);
            if (err) return err;
        }
    }
    seL4_CPtr frame = seL4_CapNull;
    err = ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &frame);
    if (err) return err;
    err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, frame, RT_VQ_SCRATCH_VA);
    if (err) return err;
    aos_log_config_t *config = (void *)RT_VQ_SCRATCH_VA;
    *config = g_log_config;
    config->role = role;
    config->slot = index;
    AGENTOS_MEMORY_FENCE();
    seL4_ARCH_Page_Unmap(frame);
    return map_frame_copy(vspace, frame, AOS_LOG_CONFIG_VA, 0);
}
#endif

/*
 * provision_fault_ring — give the fault_handler PD the RAM its fault ring
 * lives in (platform/fault_ring.h, services/fault-handler/fault_handler.c).
 *
 * fault_handler is a TCB PD (docs/TCB.md) that stores the ring header through
 * `fault_ring_vaddr` as the first thing it does. Nothing in the tree ever
 * provisioned that region, so the symbol stayed at its .bss zero and the PD
 * took a store fault at address 0x3 before it could print anything -- on
 * every architecture, from the first commit that shipped it.
 *
 * Exactly one 2 MiB frame, so the published authority row
 * (platform/authority.h) gains exactly one FRAME and stays assertable. The
 * grant is recorded in the capability ledger for the same reason every other
 * per-PD grant is: an unrecorded grant makes the authority page a lie.
 *
 * Fails closed. A fault handler with no ring is the state this function
 * exists to end; refusing the boot is strictly better than booting an image
 * whose fault reporting is dead and silent.
 */
static seL4_Error provision_fault_ring(const pd_desc_t *pd, uint32_t pd_index,
                                       seL4_CPtr vspace)
{
    _Static_assert(AOS_FAULT_RING_REGION == (1UL << seL4_ARCH_LargePageBits),
                   "fault ring region must be exactly one SDK large page");
    _Static_assert(AOS_FAULT_RING_BYTES <= AOS_FAULT_RING_REGION,
                   "fault ring must fit the region root maps for it");
    _Static_assert((AOS_FAULT_RING_VA & (AOS_FAULT_RING_REGION - 1u)) == 0u,
                   "fault ring VA must be large-page aligned");

    seL4_CPtr frame = seL4_CapNull;
    seL4_Error err = ut_alloc_cap((uint32_t)seL4_ARCH_LargePageObject, 0u, &frame);
    if (err != seL4_NoError) return err;
    err = pd_vspace_map_device_frame(vspace, frame, (seL4_Word)AOS_FAULT_RING_VA);
    if (err != seL4_NoError) return err;
    (void)cap_acct_record(seL4_CapNull, frame,
                          (uint32_t)seL4_ARCH_LargePageObject,
                          pd_index, pd->name);
    return seL4_NoError;
}

static seL4_CPtr g_host_net_mmio_frame_cap = seL4_CapNull;
static seL4_CPtr g_net_shared_frame_caps[AOS_NET_SHMEM_FRAMES];
static seL4_CPtr g_net_dma_frame_cap = seL4_CapNull;
static seL4_Error allocate_network_dma(const aos_net_pci_info_t *pci)
{
    _Static_assert(AGENTOS_NET_HOST_DMA_SIZE == (1UL << seL4_ARCH_LargePageBits),
                   "host network DMA layout must match the SDK large frame");
    seL4_Error err = ut_alloc_cap(seL4_ARCH_LargePageObject, 0u, &g_net_dma_frame_cap);
    if (err != seL4_NoError) return err;
    seL4_ARCH_Page_GetAddress_t address = seL4_ARCH_Page_GetAddress(g_net_dma_frame_cap);
    if (address.error != seL4_NoError) return address.error;
    err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace,
                                     g_net_dma_frame_cap, RT_BLK_SCRATCH_VA);
    if (err != seL4_NoError) return err;
    agentos_net_host_dma_meta_t *meta = (void *)RT_BLK_SCRATCH_VA;
    *meta = (agentos_net_host_dma_meta_t){
        .magic = AGENTOS_NET_HOST_DMA_MAGIC, .version = pci ? 2u : 1u,
        .paddr = address.paddr, .size = AGENTOS_NET_HOST_DMA_SIZE,
    };
    if (pci) *(aos_net_pci_info_t *)(RT_BLK_SCRATCH_VA + AOS_NET_PCI_INFO_OFF) = *pci;
    AGENTOS_MEMORY_FENCE();
    return seL4_ARCH_Page_Unmap(g_net_dma_frame_cap);
}
/* entropy_pd's private virtqueue/data frame. Not shared with any other PD:
 * entropy_pd is the sole owner, mirroring the net/blk DMA windows.
 * entropy_pd has no device frame on this machine at all (see
 * services/entropy-service/entropy_svc.c and docs/TCB.md) -- this is the
 * only frame the root task provisions for it. */
static seL4_CPtr g_entropy_queue_frame_cap = seL4_CapNull;
static seL4_Error allocate_entropy_queue(void)
{
    _Static_assert(AGENTOS_ENTROPY_QUEUE_SIZE == (1UL << seL4_PageBits),
                   "host entropy queue layout must match the SDK small frame");
    seL4_Error err = ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &g_entropy_queue_frame_cap);
    if (err != seL4_NoError) return err;
    seL4_ARCH_Page_GetAddress_t address = seL4_ARCH_Page_GetAddress(g_entropy_queue_frame_cap);
    if (address.error != seL4_NoError) return address.error;
    err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace,
                                     g_entropy_queue_frame_cap, RT_VQ_SCRATCH_VA);
    if (err != seL4_NoError) return err;
    agentos_entropy_shared_meta_t *meta = (agentos_entropy_shared_meta_t *)RT_VQ_SCRATCH_VA;
    *meta = (agentos_entropy_shared_meta_t){
        .magic = AGENTOS_ENTROPY_SHARED_MAGIC, .version = AGENTOS_ENTROPY_SHARED_VERSION,
        .paddr = address.paddr, .size = AGENTOS_ENTROPY_QUEUE_SIZE,
    };
    AGENTOS_MEMORY_FENCE();
    return seL4_ARCH_Page_Unmap(g_entropy_queue_frame_cap);
}
static seL4_CPtr g_host_secondary_blk_mmio_frame_cap = seL4_CapNull;
static seL4_CPtr g_gic_vcpu_frame_cap = seL4_CapNull;

static volatile uint32_t *g_uart_dr;  /* PL011 UARTDR (offset 0x00) */
static volatile uint32_t *g_uart_fr;  /* PL011 UARTFR (offset 0x18) */
#if defined(__riscv)
static volatile uint8_t *g_uart_thr;  /* NS16550A THR (offset 0x00) */
static volatile uint8_t *g_uart_lsr;  /* NS16550A LSR (offset 0x05) */
#define NS16550_LSR_THRE  0x20u       /* transmit holding register empty */
#endif

#if defined(__x86_64__)
#define X86_COM1_PORT  0x03F8u
static seL4_CPtr g_x86_com1_cap = seL4_CapNull;

static void x86_com1_out(uint16_t port, uint8_t value)
{
    if (g_x86_com1_cap != seL4_CapNull) {
        (void)seL4_X86_IOPort_Out8((seL4_X86_IOPort)g_x86_com1_cap,
                                   (seL4_Word)port,
                                   (seL4_Word)value);
    }
}

static uint8_t x86_com1_in(uint16_t port)
{
    seL4_X86_IOPort_In8_t r =
        seL4_X86_IOPort_In8((seL4_X86_IOPort)g_x86_com1_cap, port);
    if (r.error != seL4_NoError) {
        return 0x20u;
    }
    return r.result;
}

static void x86_com1_putc(char c)
{
    for (uint32_t spin = 0u; spin < 100000u; spin++) {
        if ((x86_com1_in((uint16_t)(X86_COM1_PORT + 5u)) & 0x20u) != 0u) {
            break;
        }
    }
    x86_com1_out(X86_COM1_PORT, (uint8_t)c);
}

static seL4_Word platform_debug_init(void)
{
    seL4_Word slot = ut_alloc_slot();
    if (slot == seL4_CapNull) {
        return 0u;
    }

    seL4_Error err = seL4_X86_IOPortControl_Issue(
        (seL4_X86_IOPortControl)seL4_CapIOPortControl,
        X86_COM1_PORT,
        X86_COM1_PORT + 7u,
        seL4_CapInitThreadCNode,
        slot,
        64u);
    if (err != seL4_NoError) {
        return 1u;  /* slot consumed */
    }

    g_x86_com1_cap = (seL4_CPtr)slot;
    x86_com1_out((uint16_t)(X86_COM1_PORT + 1u), 0x00u); /* disable IRQs */
    x86_com1_out((uint16_t)(X86_COM1_PORT + 3u), 0x80u); /* divisor latch */
    x86_com1_out((uint16_t)(X86_COM1_PORT + 0u), 0x03u); /* 38400 baud */
    x86_com1_out((uint16_t)(X86_COM1_PORT + 1u), 0x00u);
    x86_com1_out((uint16_t)(X86_COM1_PORT + 3u), 0x03u); /* 8N1 */
    x86_com1_out((uint16_t)(X86_COM1_PORT + 2u), 0xC7u); /* FIFO */
    x86_com1_out((uint16_t)(X86_COM1_PORT + 4u), 0x0Bu); /* DTR/RTS */
    return 1u;
}
#else
static seL4_Word platform_debug_init(void)
{
    return 0u;
}
#endif

static void dbg_puts(const char *s)
{
#if defined(__x86_64__)
    if (g_x86_com1_cap != seL4_CapNull) {
        for (; *s; s++) {
            x86_com1_putc(*s);
        }
        return;
    }
#endif
#if defined(__riscv)
    if (!g_uart_thr) {
        return;  /* UART not yet mapped; silent before step 3.5 */
    }
    for (; *s; s++) {
        while (!(*g_uart_lsr & NS16550_LSR_THRE)) {}  /* spin until TX ready */
        *g_uart_thr = (uint8_t)*s;
    }
    return;
#else
    if (!g_uart_dr) {
        return;  /* UART not yet mapped; silent before step 3.5 */
    }
    for (; *s; s++) {
        while (*g_uart_fr & (1u << 5)) {}  /* spin while TX FIFO full */
        *g_uart_dr = (uint32_t)(uint8_t)*s;
    }
#endif
}

/* ── Main boot sequence ───────────────────────────────────────────────────── */

static void dbg_hex(seL4_Word v)
{
    const char hex[] = "0123456789abcdef";
    char buf[19];
    buf[0] = '0'; buf[1] = 'x';
    for (int i = 0; i < 16; i++)
        buf[2 + i] = hex[(v >> (60 - i * 4)) & 0xf];
    buf[18] = '\0';
    dbg_puts(buf);
}

#if defined(__aarch64__)
/* The UART has already moved to serial_pd when guest mappings are created.
 * Failure diagnostics must use that driver, just like root fault probes. */
static serial_log_t *root_diagnostic_log(void)
{
    static serial_log_t log;
    if (log.ep != seL4_CapNull) return &log;
    seL4_CPtr frame = ut_alloc_slot();
    if (frame == seL4_CapNull || g_serial_shmem_frame_cap == seL4_CapNull ||
        seL4_CNode_Copy(seL4_CapInitThreadCNode, frame, 64u,
            seL4_CapInitThreadCNode, g_serial_shmem_frame_cap,
            64u, seL4_AllRights) != seL4_NoError ||
        pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, frame,
            AGENTOS_SERIAL_SHMEM_VA) != seL4_NoError) return NULL;
    log.ep = ep_alloc_for_service(SVC_ID_SERIAL);
    return log.ep != seL4_CapNull ? &log : NULL;
}

static void report_guest_gic_failure(const char *message)
{
    serial_log_t *log = root_diagnostic_log();
    if (!log) return;
#if AGENTOS_GUEST_GIC_FAILURE_PROBE == 1
    serial_log_puts(log, "[rt] GIC failure probe: missing frame\n");
#elif AGENTOS_GUEST_GIC_FAILURE_PROBE == 2
    serial_log_puts(log, "[rt] GIC failure probe: page mapping\n");
#elif AGENTOS_GUEST_GIC_FAILURE_PROBE == 3
    serial_log_puts(log, "[rt] GIC failure probe: capability copy\n");
#endif
    serial_log_puts(log, message);
}
#endif

static int name_eq(const char *a, const char *b)
{
    while (*a && *b && *a == *b) { a++; b++; }
    return (*a == '\0' && *b == '\0');
}

static int pd_is_guest_vmm(const pd_desc_t *pd)
{
    return pd->self_svc_id == SVC_ID_GUEST_VMM_PRIMARY ||
           pd->self_svc_id == SVC_ID_GUEST_VMM_SECONDARY;
}

static int serial_client(const pd_desc_t *pd)
{
    return name_eq(pd->name, "log_drain") || pd_is_guest_vmm(pd) ||
           name_eq(pd->name, "cc_pd") || name_eq(pd->name, "native_rust_client") ||
           name_eq(pd->name, "cap_lend_lender") || name_eq(pd->name, "cap_lend_borrower") ||
           name_eq(pd->name, "child_spawn_parent") || name_eq(pd->name, "framebuffer_client0") ||
           name_eq(pd->name, "framebuffer_client1") || name_eq(pd->name, "display_ramfb") ||
           name_eq(pd->name, "framebuffer_queue") || name_eq(pd->name, "test_runner");
}

#ifdef __aarch64__
_Static_assert(SYSTEM_MAX_PDS == SERIAL_TRANSFER_CLIENTS && SVC_ID_SERIAL == 2u,
               "PL011 badge and mask contract");
static seL4_CPtr serial_frames[SYSTEM_MAX_PDS];

/* Prepare the complete set before starting any caller, irrespective of
 * descriptor order. The original unbadged page is reserved for root. */
static int allocate_serial_clients(const system_desc_t *sys)
{
    if (!g_serial_shmem_frame_cap || sys->pd_count > SYSTEM_MAX_PDS) return 0;
    for (uint32_t i = 0; i < sys->pd_count; ++i) {
        if (!serial_client(&sys->pds[i])) continue;
        if (ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &serial_frames[i])) return 0;
    }
    return 1;
}

static seL4_Error map_serial_driver(seL4_CPtr vspace, const system_desc_t *sys)
{
    seL4_Error err = map_frame_copy(vspace, g_serial_shmem_frame_cap,
                                    SERIAL_TRANSFER_SERVER_VA, 1);
    if (err) return err;
    serial_transfer_policy_t policy = {0};
    for (uint32_t i = 0; i < sys->pd_count; ++i) {
        if (!serial_frames[i]) continue;
        err = map_frame_copy(vspace, serial_frames[i],
            SERIAL_TRANSFER_SERVER_VA + (i + 1u) * SERIAL_TRANSFER_PAGE, 1);
        if (err) return err;
        uint64_t bit = UINT64_C(1) << i;
        policy.clients |= bit;
        if (sys->pds[i].self_svc_id == SVC_ID_LOG_DRAIN) {
            if (policy.collector_badge) return seL4_InvalidArgument;
            policy.collector_badge = SERIAL_TRANSFER_BADGE(i);
        }
#ifdef AGENTOS_SERIAL_RX_TEST
        if (name_eq(sys->pds[i].name, "child_spawn_parent")) policy.receive |= bit;
#endif
#ifdef AGENTOS_SEL4_TEST_IMAGE
        if (name_eq(sys->pds[i].name, "test_runner")) {
            policy.receive |= bit;
            policy.configure |= bit;
        }
#endif
    }
    seL4_CPtr frame;
    err = ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &frame);
    if (err) return err;
    err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, frame, RT_VQ_SCRATCH_VA);
    if (err) return err;
    *(serial_transfer_policy_t *)RT_VQ_SCRATCH_VA = policy;
    AGENTOS_MEMORY_FENCE();
    err = seL4_ARM_Page_Unmap(frame);
    if (err) return err;
    return map_frame_copy(vspace, frame, SERIAL_TRANSFER_CONFIG_VA, 0);
}
#endif

static int pd_is_serial_frontend(const pd_desc_t *pd)
{
#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET) && !defined(AGENTOS_X86_CC_PCI)
    return pd->self_svc_id == SVC_ID_SERIAL;
#else
    return pd->self_svc_id == SVC_ID_CC_PD;
#endif
}

static int pd_is_secondary_guest_vmm(const pd_desc_t *pd)
{
    return pd->self_svc_id == SVC_ID_GUEST_VMM_SECONDARY;
}

#if defined(__aarch64__)
#ifdef AGENTOS_GUEST_EXPORT_TEST
#include "contracts/guest_export.h"
static seL4_CPtr export_frame;
static seL4_CPtr export_dist_frame;
#endif
static seL4_Error reserve_guest_ram_frames(const system_desc_t *sys)
{
    const size_t large_page = (size_t)1u << seL4_ARCH_LargePageBits;
    uint32_t next_frame = 0u;

    g_guest_ram_reservation_count = 0u;
    for (uint32_t i = 0u; i < sys->pd_count; i++) {
        const pd_desc_t *pd = &sys->pds[i];
        if (!pd_is_guest_vmm(pd)) {
            continue;
        }
        for (uint8_t j = 0u; j < pd->mr_count; j++) {
            const memory_region_desc_t *mr = &pd->memory_regions[j];
            if (!name_eq(mr->name, "guest_ram")) continue;
            if ((mr->size & (large_page - 1u)) != 0u ||
                g_guest_ram_reservation_count >=
                    AOS_MAX_GUEST_RAM_REGIONS) {
                return seL4_InvalidArgument;
            }
            uint32_t count = (uint32_t)(mr->size / large_page);
            if (count == 0u ||
                count > AOS_MAX_GUEST_LARGE_FRAMES - next_frame) {
                return seL4_NotEnoughMemory;
            }

            guest_ram_reservation_t *reservation =
                &g_guest_ram_reservations[g_guest_ram_reservation_count];
            reservation->pd_index = i;
            reservation->mr_index = j;
            reservation->first_frame = (uint16_t)next_frame;
            reservation->frame_count = (uint16_t)count;
            for (uint32_t frame = 0u; frame < count; frame++) {
                seL4_Error err = ut_alloc_cap(
                    seL4_UntypedObject, seL4_ARCH_LargePageBits,
                    &g_guest_ram_pools[next_frame]);
                if (err != seL4_NoError) return err;
                seL4_Word frame_slot = ut_alloc_slot();
                if (frame_slot == seL4_CapNull) return seL4_NotEnoughMemory;
                err = seL4_Untyped_Retype(g_guest_ram_pools[next_frame],
                    seL4_ARCH_LargePageObject, 0u,
                    seL4_CapInitThreadCNode, 0u, 0u, frame_slot, 1u);
                if (err != seL4_NoError) return err;
                g_guest_large_frames[next_frame] = frame_slot;
                next_frame++;
            }
            g_guest_ram_reservation_count++;
        }
    }
#ifdef AGENTOS_GUEST_EXPORT_TEST
    seL4_Error err = ut_alloc_cap(seL4_ARM_SmallPageObject, 0, &export_frame);
    if (err) return err;
    err = ut_alloc_cap(seL4_ARM_SmallPageObject, 0, &export_dist_frame);
    if (err) return err;
    seL4_ARM_Page_GetAddress_t control = seL4_ARM_Page_GetAddress(export_frame);
    if (control.error) return control.error;
    dbg_puts("[rt] export page=");
    dbg_hex(control.paddr);
    dbg_puts("\n");
#endif
    return seL4_NoError;
}

static const guest_ram_reservation_t *
guest_ram_reservation_for(uint32_t pd_index, uint8_t mr_index)
{
    for (uint32_t i = 0u; i < g_guest_ram_reservation_count; i++) {
        const guest_ram_reservation_t *reservation =
            &g_guest_ram_reservations[i];
        if (reservation->pd_index == pd_index &&
            reservation->mr_index == mr_index) {
            return reservation;
        }
    }
    return NULL;
}

static seL4_Error map_guest_ram_reservation(
    const guest_ram_reservation_t *reservation,
    seL4_CPtr vmm_cnode, seL4_Word cnode_bits,
    seL4_CPtr vmm_vspace, seL4_CPtr guest_vspace,
    seL4_Word hva_base, seL4_Word gpa_base, int writable)
{
    if (cnode_bits != AOS_GUEST_RAM_CNODE_BITS ||
        reservation->frame_count > AOS_GUEST_RAM_MAX_FRAMES)
        return seL4_InvalidArgument;
    seL4_Error err = pd_vspace_map_reserved_region(
        guest_vspace, gpa_base,
        &g_guest_large_frames[reservation->first_frame],
        reservation->frame_count, writable);
    if (err != seL4_NoError) return err;

    for (uint32_t i = 0u; i < reservation->frame_count; i++) {
        seL4_Word alias_slot = ut_alloc_slot();
        if (alias_slot == seL4_CapNull) return seL4_NotEnoughMemory;
        err = seL4_CNode_Copy(
            seL4_CapInitThreadCNode, alias_slot, 64u,
            seL4_CapInitThreadCNode,
            g_guest_large_frames[reservation->first_frame + i], 64u,
            seL4_AllRights);
        if (err != seL4_NoError) return err;
        g_guest_large_frame_aliases[reservation->first_frame + i] =
            (seL4_CPtr)alias_slot;
    }
    err = pd_vspace_map_reserved_region(
        vmm_vspace, hva_base,
        &g_guest_large_frame_aliases[reservation->first_frame],
        reservation->frame_count, writable);
    if (err != seL4_NoError) return err;

    const seL4_CPtr sources[] = {vmm_cnode, vmm_vspace, guest_vspace};
#ifdef AGENTOS_GUEST_EXPORT_TEST
    /* Before handing off the pools, publish the boot allocation to a
     * VMM-private page. No guest mapping and no new cap in the VMM. */
    if (g_guest_ram_reservation_count != 1 || reservation->frame_count != EXPORT_FRAMES)
        return seL4_InvalidArgument;
    err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, export_frame,
                                     RT_BLK_SCRATCH_VA + 4096);
    if (err != seL4_NoError) return err;
    guest_export_t *out = (void *)(RT_BLK_SCRATCH_VA + 4096);
    out->magic = EXPORT_MAGIC;
    out->version = EXPORT_VERSION;
    seL4_ARM_Page_GetAddress_t dist = seL4_ARM_Page_GetAddress(export_dist_frame);
    if (dist.error) return dist.error;
    out->dist_phys = dist.paddr;
    out->frames = reservation->frame_count;
    out->gpa = gpa_base;
    for (unsigned i = 0; i < out->frames; i++) {
        seL4_ARM_Page_GetAddress_t a = seL4_ARM_Page_GetAddress(g_guest_large_frames[i]);
        if (a.error) return a.error;
        out->phys[i] = a.paddr;
    }
    err = seL4_ARM_Page_Unmap(export_frame);
    if (err != seL4_NoError) return err;
    err = pd_vspace_map_device_frame(vmm_vspace, export_frame, EXPORT_VA);
    if (err != seL4_NoError) return err;
    err = pd_vspace_map_device_frame(vmm_vspace, export_dist_frame, EXPORT_DIST_VA);
    if (err != seL4_NoError) return err;
#endif
    const seL4_Word slots[] = {AOS_GUEST_RAM_SELF_CNODE,
        AOS_GUEST_RAM_VMM_VSPACE, AOS_GUEST_RAM_GUEST_VSPACE};
    for (uint32_t i = 0u; i < 3u; i++) {
        err = seL4_CNode_Copy(vmm_cnode, slots[i], cnode_bits,
            seL4_CapInitThreadCNode, sources[i], 64u, seL4_AllRights);
        if (err != seL4_NoError) return err;
    }
    for (uint32_t i = 0u; i < reservation->frame_count; i++) {
        err = seL4_CNode_Move(vmm_cnode, AOS_GUEST_RAM_POOL_BASE + i,
            cnode_bits, seL4_CapInitThreadCNode,
            g_guest_ram_pools[reservation->first_frame + i], 64u);
        if (err != seL4_NoError) return err;
        g_guest_ram_pools[reservation->first_frame + i] = seL4_CapNull;
    }
    return seL4_NoError;
}
#endif

#ifdef AGENTOS_DISPLAY_RAMFB
static seL4_Error display_allocate(void)
{
    seL4_CPtr pool;
    seL4_Error err=ut_alloc_cap(seL4_UntypedObject,23u,&pool);
    if (err!=seL4_NoError) return err;
    for (unsigned i=0;i<4;++i) {
        g_display_banks[i]=ut_alloc_slot();
        if (!g_display_banks[i] || (i && g_display_banks[i]!=g_display_banks[0]+i))
            return seL4_NotEnoughMemory;
    }
    err=seL4_Untyped_Retype(pool,seL4_ARM_LargePageObject,0,
        seL4_CapInitThreadCNode,0,0,g_display_banks[0],4);
    if (err!=seL4_NoError) return err;
    uint64_t bank_pa=0;
    for (unsigned i=0;i<4;++i) {
        seL4_ARCH_Page_GetAddress_t address=seL4_ARCH_Page_GetAddress(g_display_banks[i]);
        if (address.error) return address.error;
        if (!i) bank_pa=address.paddr;
        if (address.paddr!=bank_pa+(uint64_t)i*0x200000u) return seL4_InvalidArgument;
    }
    err=ut_alloc_cap(seL4_ARM_LargePageObject,0,&g_display_dma);
    if (err==seL4_NoError) err=ut_alloc_cap(seL4_ARM_LargePageObject,0,&g_display_queue);
    if (err==seL4_NoError) err=ut_alloc_device_cap(AOS_DISPLAY_FWCFG_PA,&g_display_mmio);
    for (unsigned i=0;i<2 && err==seL4_NoError;++i)
        err=ut_alloc_cap(seL4_NotificationObject,seL4_NotificationBits,&g_display_notify[i]);
    if (err!=seL4_NoError) return err;
    seL4_ARCH_Page_GetAddress_t address=seL4_ARCH_Page_GetAddress(g_display_dma);
    if (address.error) return address.error;
    err=pd_vspace_map_device_frame(seL4_CapInitThreadVSpace,g_display_dma,RT_BLK_SCRATCH_VA);
    if (err!=seL4_NoError) return err;
    *(aos_display_meta_t *)RT_BLK_SCRATCH_VA=(aos_display_meta_t){
        .magic=AOS_DISPLAY_META_MAGIC,.version=1,.dma_physical=address.paddr,
        .bank_physical={bank_pa,bank_pa+AOS_DISPLAY_BANK_STRIDE},
        .bank_bytes=AOS_DISPLAY_BANK_STRIDE};
    __asm__ volatile("dsb sy" ::: "memory");
    return seL4_ARCH_Page_Unmap(g_display_dma);
}
static seL4_Error display_map(seL4_CPtr vspace,seL4_CPtr frame,seL4_Word va)
{
    seL4_Word copy=ut_alloc_slot();
    if (!copy) return seL4_NotEnoughMemory;
    seL4_Error err=seL4_CNode_Copy(seL4_CapInitThreadCNode,copy,64,
        seL4_CapInitThreadCNode,frame,64,seL4_AllRights);
    return err==seL4_NoError ? pd_vspace_map_device_frame(vspace,copy,va) : err;
}
static seL4_Error display_grant(const pd_desc_t *pd,seL4_CPtr cnode,seL4_CPtr vspace)
{
    const unsigned driver=pd->self_svc_id==SVC_ID_DISPLAY_RAMFB;
    const unsigned own=driver ? 0 : 1;
    seL4_Error err=display_map(vspace,g_display_queue,AOS_DISPLAY_QUEUE_VA);
    if (err==seL4_NoError) err=seL4_CNode_Copy(cnode,PD_CNODE_SLOT_DISPLAY_WAIT,
        pd->cnode_size_bits,seL4_CapInitThreadCNode,g_display_notify[own],64,
        seL4_CapRights_new(0,0,1,0));
    if (err==seL4_NoError) err=seL4_CNode_Copy(cnode,PD_CNODE_SLOT_DISPLAY_PEER_NOTIFY,
        pd->cnode_size_bits,seL4_CapInitThreadCNode,g_display_notify[1-own],64,
        seL4_CapRights_new(0,0,0,1));
    if (driver) {
        if (err==seL4_NoError) err=display_map(vspace,g_display_dma,AOS_DISPLAY_DMA_VA);
        if (err==seL4_NoError) err=display_map(vspace,g_display_mmio,AOS_DISPLAY_MMIO_VA);
        for (unsigned i=0;i<4 && err==seL4_NoError;++i)
            err=display_map(vspace,g_display_banks[i],AOS_DISPLAY_BANK_VA+i*0x200000u);
    }
    return err;
}
#endif

/* True iff name starts with prefix. */
static int name_has_prefix(const char *name, const char *prefix)
{
    while (*prefix) {
        if (*name != *prefix) return 0;
        name++; prefix++;
    }
    return 1;
}

/*
 * pd_is_parameterized — true for PDs that consume a per-instance startup
 * record (agentos-3ev): swap_slot[_N], app_slot[_N], wg_net, vibe_swap.
 */
static int pd_is_parameterized(const char *name)
{
    return name_has_prefix(name, "swap_slot") ||
           name_has_prefix(name, "app_slot")  ||
           name_eq(name, "wg_net")            ||
           name_eq(name, "vibe_swap");
}

/*
 * pd_startup_slot_id — derive the per-instance slot id from a PD name of the
 * form "<base>_<n>" (e.g. swap_slot_2 → 2).  Names without a numeric suffix
 * (e.g. "wg_net", "swap_slot") map to slot 0.
 */
static uint32_t pd_startup_slot_id(const char *name)
{
    const char *last_us = 0;
    for (const char *p = name; *p; p++) {
        if (*p == '_') last_us = p;
    }
    if (!last_us || last_us[1] == '\0') return 0u;
    uint32_t v = 0u;
    for (const char *d = last_us + 1; *d; d++) {
        if (*d < '0' || *d > '9') return 0u;  /* non-numeric suffix → slot 0 */
        v = v * 10u + (uint32_t)(*d - '0');
    }
    return v;
}

/*
 * pd_fill_startup_record — populate *rec for a parameterized PD.
 *
 * Slot id comes from the PD name suffix.  The controller-notification cap and
 * peer endpoint caps are taken from the CNode slots the root task already
 * provisions for this PD via pd->init_eps[] (see PD_CNODE_SLOT_* in
 * system_desc.h).  This replaces the legacy hard-coded slot 0 / NULL cap.
 *
 * Until these PDs are listed in the system descriptor with concrete init_eps,
 * the cap fields resolve to PD_STARTUP_CAP_NONE, which the wrappers treat
 * exactly like the old default — but the slot id is now always correct.
 */
static void pd_fill_startup_record(const pd_desc_t *pd, pd_startup_record_t *rec)
{
    pd_startup_record_init(rec);
    rec->slot_id = pd_startup_slot_id(pd->name);

    /*
     * Translate the PD's already-provisioned init_eps into the record's cap
     * fields, expressed as CNode slot numbers (valid as seL4_CPtr in the PD's
     * own cap space):
     *   - an init_ep destined for the cap-broker slot is surfaced as the
     *     controller-notification cap (the broker is the controller path);
     *   - every non-standard init_ep (slot >= PD_CNODE_SLOT_VIBE_ENGINE_EP) is
     *     surfaced as a generic peer ep, so vibe_swap's four worker eps and
     *     app_slot's spawn-server ep become visible to the wrapper.
     * Standard reserved slots (nameserver, serial, log_drain, self, …) are not
     * per-instance peers and are intentionally skipped.
     */
    uint32_t peer_n = 0u;
    for (uint32_t e = 0u; e < pd->init_ep_count && e < PD_MAX_INIT_EPS; e++) {
        uint16_t slot = pd->init_eps[e].cnode_slot;
        if (slot == PD_CNODE_SLOT_CAP_BROKER_EP) {
            rec->controller_ntfn = (uint32_t)slot;
        } else if (slot >= PD_CNODE_SLOT_VIBE_ENGINE_EP &&
                   peer_n < PD_STARTUP_MAX_PEER_EPS) {
            rec->peer_ep[peer_n++] = (uint32_t)slot;
        }
    }
    rec->peer_ep_count = peer_n;
}

/*
 * provision_pd_startup_record — allocate a frame, write the populated record
 * via a root-task scratch mapping, then remap it read-into the PD's VSpace at
 * PD_STARTUP_RECORD_VA.  Mirrors the cc_pd startup-record mechanism.
 *
 * Returns seL4_NoError on success.  A single frame cap can only be mapped
 * once, so we unmap from the root task before mapping into the PD.
 */
static seL4_Error provision_pd_startup_record(const pd_desc_t *pd,
                                              seL4_CPtr pd_vspace)
{
    seL4_CPtr frame = seL4_CapNull;
    seL4_Error ve = ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &frame);
    if (ve != seL4_NoError) return ve;

    ve = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, frame,
                                    RT_VQ_SCRATCH_VA);
    if (ve != seL4_NoError) return ve;

    pd_startup_record_t *rec = (pd_startup_record_t *)RT_VQ_SCRATCH_VA;
    pd_fill_startup_record(pd, rec);
    AGENTOS_MEMORY_FENCE();

    seL4_ARCH_Page_Unmap(frame);
    return pd_vspace_map_device_frame(pd_vspace, frame, PD_STARTUP_RECORD_VA);
}

#ifdef CONFIG_KERNEL_MCS
static seL4_Word sched_node_for_pd(const pd_desc_t *pd)
{
    if (pd_is_secondary_guest_vmm(pd)) {
        return 1u;
    }
    return 0u;
}

static seL4_CPtr schedcontrol_for_node(const seL4_BootInfo *bi, seL4_Word node)
{
    if (node >= bi->numNodes) {
        node = 0u;
    }
    if (bi->schedcontrol.start + node >= bi->schedcontrol.end) {
        node = 0u;
    }
    return (seL4_CPtr)(bi->schedcontrol.start + node);
}
#endif

#if defined(__aarch64__) || defined(AGENTOS_X86_FIRMWARE_RESET)
static seL4_Error create_guest_asid_pool(seL4_CPtr *asid_pool)
{
    seL4_CPtr backing = seL4_CapNull;
    seL4_Error err = ut_alloc_cap(seL4_UntypedObject, seL4_ASIDPoolBits, &backing);
    if (err != seL4_NoError) return err;
    *asid_pool = ut_alloc_slot();
    if (*asid_pool == seL4_CapNull) return seL4_NotEnoughMemory;
#if defined(__aarch64__)
    return seL4_ARM_ASIDControl_MakePool(seL4_CapASIDControl, backing,
        seL4_CapInitThreadCNode, *asid_pool, 64u);
#else
    return seL4_X86_ASIDControl_MakePool(seL4_CapASIDControl, backing,
        seL4_CapInitThreadCNode, *asid_pool, 64u);
#endif
}
#endif

#if defined(__aarch64__)
static seL4_Error setup_vmm_guest_vcpu(const pd_desc_t *pd,
                                        uint32_t         pd_index,
                                        seL4_CPtr        pd_cnode,
                                        seL4_CPtr        guest_vspace,
                                        seL4_CPtr        ipc_buf_cap,
                                        seL4_Word        ipc_buf_va,
                                        seL4_CPtr        self_ep,
                                        const seL4_BootInfo *bi)
{
    if (!pd_is_guest_vmm(pd)) {
        return seL4_NoError;
    }

    if (self_ep == seL4_CapNull) {
        dbg_puts("[rt] VMM guest setup skipped: missing self endpoint\n");
        return seL4_InvalidCapability;
    }

    _Static_assert(AOS_GUEST_EXECUTION_POOL_CAP > AOS_GUEST_RAM_GUEST_VSPACE &&
                   AOS_GUEST_IPC_FRAME_CAP < AOS_GUEST_RAM_POOL_BASE,
                   "execution authority must not overlap guest RAM slots");
    _Static_assert(seL4_TCBBits <= AOS_GUEST_EXECUTION_POOL_BITS - 2u &&
                   seL4_ARM_VCPUBits <= AOS_GUEST_EXECUTION_POOL_BITS - 2u &&
                   seL4_PageBits <= AOS_GUEST_EXECUTION_POOL_BITS - 2u,
                   "guest execution objects must fit their private pool");
#ifdef CONFIG_KERNEL_MCS
    _Static_assert(AOS_GUEST_SC_BITS <= AOS_GUEST_EXECUTION_POOL_BITS - 2u,
                   "guest scheduling context must fit its private pool");
#endif
    if (pd->cnode_size_bits != AOS_GUEST_RAM_CNODE_BITS)
        return seL4_InvalidArgument;
    seL4_CPtr execution_pool = seL4_CapNull;
    seL4_Error err = ut_alloc_cap(seL4_UntypedObject,
        AOS_GUEST_EXECUTION_POOL_BITS, &execution_pool);
    if (err != seL4_NoError) return err;

    seL4_Word guest_tcb_slot = ut_alloc_slot();
    seL4_Word guest_vcpu_slot = ut_alloc_slot();
    if (guest_tcb_slot == seL4_CapNull ||
        guest_vcpu_slot == seL4_CapNull) {
        dbg_puts("[rt] VMM guest setup failed: no root CNode slots\n");
        return seL4_NotEnoughMemory;
    }

    err = seL4_Untyped_Retype(execution_pool, seL4_TCBObject, 0u,
        seL4_CapInitThreadCNode, 0u, 0u, guest_tcb_slot, 1u);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest TCB alloc err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }

    err = seL4_Untyped_Retype(execution_pool, seL4_ARM_VCPUObject, 0u,
        seL4_CapInitThreadCNode, 0u, 0u, guest_vcpu_slot, 1u);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest VCPU alloc err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }

    seL4_CPtr guest_ipc_cap = ut_alloc_slot();
    if (guest_ipc_cap == seL4_CapNull) return seL4_NotEnoughMemory;
    err = seL4_Untyped_Retype(execution_pool, seL4_ARM_SmallPageObject, 0u,
        seL4_CapInitThreadCNode, 0u, 0u, guest_ipc_cap, 1u);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest IPC frame alloc err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }
    err = pd_vspace_map_device_frame(guest_vspace, guest_ipc_cap,
                                     VMM_GUEST_IPC_BUF_VA);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest IPC map err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }
    (void)ipc_buf_va;
    (void)ipc_buf_cap;

    seL4_Word cspace_root_data =
        (seL4_Word)(seL4_WordBits - (uint32_t)pd->cnode_size_bits);
    err = seL4_TCB_Configure((seL4_CPtr)guest_tcb_slot,
                              pd_cnode,
                              cspace_root_data,
                              guest_vspace,
                              0u,
                              VMM_GUEST_IPC_BUF_VA,
                              guest_ipc_cap);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest TCB configure err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }

#ifdef CONFIG_KERNEL_MCS
    seL4_Word guest_sc_slot = ut_alloc_slot();
    if (guest_sc_slot == seL4_CapNull) {
        dbg_puts("[rt] VMM guest SC slot alloc failed\n");
        return seL4_NotEnoughMemory;
    }

    err = seL4_Untyped_Retype(execution_pool, seL4_SchedContextObject,
        AOS_GUEST_SC_BITS, seL4_CapInitThreadCNode, 0u, 0u,
        guest_sc_slot, 1u);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest SC alloc err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }

    err = seL4_SchedControl_ConfigureFlags(
              schedcontrol_for_node(bi, sched_node_for_pd(pd)),
              (seL4_SchedContext)guest_sc_slot,
              AOS_GUEST_CLIENT_BUDGET_US(pd_is_secondary_guest_vmm(pd) ? 1u : 0u),
              AOS_GUEST_CLIENT_PERIOD_US(pd_is_secondary_guest_vmm(pd) ? 1u : 0u),
              AOS_GUEST_EXTRA_REFILLS,
              0u,
              0u);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest SC configure err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }

    err = seL4_TCB_SetSchedParams((seL4_CPtr)guest_tcb_slot,
                                  seL4_CapInitThreadTCB,
                                  255u,
                                  VMM_GUEST_PRIORITY,
                                  (seL4_CPtr)guest_sc_slot,
                                  /* Guest faults must land on the VMM listen EP.
                                   * PD TCBs use a raw endpoint cap here (g_fault_ep).
                                   * A badged mint was accepted but VCPUFaults still
                                   * arrived on the root-task fault EP instead. */
                                  self_ep);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest SetSchedParams err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }
#else
    err = seL4_TCB_SetPriority((seL4_CPtr)guest_tcb_slot,
                               seL4_CapInitThreadTCB,
                               VMM_GUEST_PRIORITY);
    if (err != seL4_NoError) {
        return err;
    }
#endif

    err = seL4_ARM_VCPU_SetTCB((seL4_ARM_VCPU)guest_vcpu_slot,
                               (seL4_TCB)guest_tcb_slot);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest VCPU bind err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }

    err = seL4_CNode_Copy(pd_cnode,
                          VMM_GUEST_TCB_SLOT_BASE,
                          (uint8_t)pd->cnode_size_bits,
                          seL4_CapInitThreadCNode,
                          guest_tcb_slot,
                          64u,
                          seL4_AllRights);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest TCB copy err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }

    err = seL4_CNode_Copy(pd_cnode,
                          VMM_GUEST_VCPU_SLOT_BASE,
                          (uint8_t)pd->cnode_size_bits,
                          seL4_CapInitThreadCNode,
                          guest_vcpu_slot,
                          64u,
                          seL4_AllRights);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest VCPU copy err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }

    cap_acct_record(seL4_CapNull, (seL4_CPtr)guest_tcb_slot,
                    seL4_TCBObject, pd_index, pd->name);
    cap_acct_record(seL4_CapNull, (seL4_CPtr)guest_vcpu_slot,
                    seL4_ARM_VCPUObject, pd_index, pd->name);
#ifdef CONFIG_KERNEL_MCS
    /* The VMM pauses execution by detaching this SC from its guest TCB.
     * Unlike TCB_Suspend, that preserves queued guest fault IPC. */
    err = seL4_CNode_Copy(pd_cnode,
                          AOS_GUEST_SC_CAP_BASE,
                          (uint8_t)pd->cnode_size_bits,
                          seL4_CapInitThreadCNode,
                          guest_sc_slot,
                          64u,
                          seL4_AllRights);
    if (err != seL4_NoError) {
        dbg_puts("[rt] VMM guest SC copy err=");
        dbg_hex((seL4_Word)err);
        dbg_puts("\n");
        return err;
    }
    cap_acct_record(seL4_CapNull, (seL4_CPtr)guest_sc_slot,
                    seL4_SchedContextObject, pd_index, pd->name);
    unsigned owner = pd_is_secondary_guest_vmm(pd) ? 1u : 0u;
    seL4_CPtr exchange = seL4_CapNull;
    err = ut_alloc_cap(seL4_CapTableObject, AOS_GUEST_SCHED_EXCHANGE_BITS, &exchange);
    if (err != seL4_NoError) return err;
    seL4_CPtr objects[AOS_GUEST_SCHED_OBJECTS] = {guest_tcb_slot, guest_sc_slot, self_ep};
    for (unsigned slot = 0; slot < AOS_GUEST_SCHED_OBJECTS; slot++) {
        err = seL4_CNode_Copy(exchange, slot, AOS_GUEST_SCHED_EXCHANGE_BITS,
            seL4_CapInitThreadCNode, objects[slot], 64u, seL4_AllRights);
        if (err != seL4_NoError) return err;
    }
    err = seL4_CNode_Copy(pd_cnode, AOS_GUEST_SCHED_EXCHANGE_CAP,
        pd->cnode_size_bits, seL4_CapInitThreadCNode, exchange, 64u, seL4_AllRights);
    if (err != seL4_NoError) return err;
    err = seL4_CNode_Copy(exchange, AOS_GUEST_GIC_VSPACE_EXCHANGE_SLOT,
        AOS_GUEST_SCHED_EXCHANGE_BITS, seL4_CapInitThreadCNode,
        guest_vspace, 64u, seL4_AllRights);
    if (err != seL4_NoError) return err;
    g_guest_sched_exchange[owner] = exchange;
    g_guest_sched_control[owner] = schedcontrol_for_node(bi, sched_node_for_pd(pd));
#endif

    err = seL4_CNode_Copy(pd_cnode, AOS_GUEST_IPC_FRAME_CAP,
        (uint8_t)pd->cnode_size_bits, seL4_CapInitThreadCNode,
        guest_ipc_cap, 64u, seL4_AllRights);
    if (err != seL4_NoError) return err;
    err = seL4_CNode_Move(pd_cnode, AOS_GUEST_EXECUTION_POOL_CAP,
        (uint8_t)pd->cnode_size_bits, seL4_CapInitThreadCNode,
        execution_pool, 64u);
    if (err != seL4_NoError) return err;
    dbg_puts("[rt] private guest execution pool delegated to owning VMM\n");

    dbg_puts("[rt] VMM guest caps installed tcb=");
    dbg_hex((seL4_Word)guest_tcb_slot);
    dbg_puts(" vcpu=");
    dbg_hex((seL4_Word)guest_vcpu_slot);
    dbg_puts(" ipc_va=");
    dbg_hex((seL4_Word)VMM_GUEST_IPC_BUF_VA);
    dbg_puts("\n");
    return seL4_NoError;
}
#endif

#if defined(__x86_64__) && defined(AGENTOS_X86_VTX)
/*
 * Provision the deliberately small VMX/EPT qualification guest.  On x86 a
 * SysVMEnter call runs the VCPU bound to the calling VMM TCB, unlike the
 * AArch64 guest-TCB model above. The first frame contains HLT at GPA 0x1000;
 * four further frames form its long-mode guest page-table walk. Their EPT
 * mappings have no host-device capability or guest I/O authority.
 */
#ifdef AGENTOS_X86_FIRMWARE_RESET
#include "contracts/x86_runner.h"
extern const uint8_t _binary_x86_firmware_bin_start[];
extern const uint8_t _binary_x86_firmware_bin_end[];

static seL4_Error setup_x86_firmware(const pd_desc_t *pd, uint32_t pd_index,
                                    seL4_CPtr pd_cnode, seL4_CPtr vmm_tcb,
                                    seL4_CPtr vmm_vspace)
{
    /* The runner is provisioned first with its own native address space and
     * IPC buffer. Only its owning coordinator receives this invocation cap. */
    aos_x86_runner_owner_t *runners = aos_x86_runner_owner(
        g_x86_runner_owners, X86_RUNNER_OWNER_COUNT, pd->self_svc_id);
    if (!runners || !runners->tcb[0] || !runners->tcb[1])
        return seL4_InvalidCapability;
    vmm_tcb = runners->tcb[0];
    seL4_CPtr runner_ep = ep_alloc_for_service(runners->service[0]);
    if (runner_ep == seL4_CapNull) return seL4_NotEnoughMemory;
    seL4_Error runner_err = seL4_CNode_Mint(pd_cnode,AOS_X86_RUNNER_ENDPOINT_CAP,
        pd->cnode_size_bits,seL4_CapInitThreadCNode,runner_ep,64u,
        seL4_CapRights_new(1u,0u,0u,1u),AOS_X86_RUNNER_OWNER_BADGE);
    if (runner_err != seL4_NoError) return runner_err;
    runner_ep=ep_alloc_for_service(runners->service[1]);
    if (runner_ep==seL4_CapNull) return seL4_NotEnoughMemory;
    runner_err=seL4_CNode_Mint(pd_cnode,AOS_X86_AP_RUNNER_ENDPOINT_CAP,
        pd->cnode_size_bits,seL4_CapInitThreadCNode,runner_ep,64u,
        seL4_CapRights_new(1u,0u,0u,1u),AOS_X86_RUNNER_OWNER_BADGE);
    if (runner_err!=seL4_NoError) return runner_err;
    if (!pd_is_guest_vmm(pd) ||
        pd->cnode_size_bits != AOS_GUEST_RAM_CNODE_BITS ||
        (uintptr_t)_binary_x86_firmware_bin_end -
        (uintptr_t)_binary_x86_firmware_bin_start != AOS_X86_FIRMWARE_BYTES) {
        return seL4_InvalidArgument;
    }
    seL4_CPtr objects[AOS_X86_GUEST_OBJECT_COUNT] = {0};
    seL4_CPtr object_pool = seL4_CapNull;
    seL4_Error err = ut_alloc_cap(seL4_UntypedObject,
        AOS_X86_GUEST_OBJECT_POOL_BITS, &object_pool);
    if (err != seL4_NoError) return err;
    for (unsigned i = 0u; i < AOS_X86_GUEST_OBJECT_COUNT; i++) {
        objects[i] = ut_alloc_slot();
        if (objects[i] == seL4_CapNull) return seL4_NotEnoughMemory;
    }
    seL4_CPtr cpu_pool=ut_alloc_slot();
    if (cpu_pool==seL4_CapNull) return seL4_NotEnoughMemory;
    seL4_CPtr ap_pool=ut_alloc_slot();
    if (ap_pool==seL4_CapNull) return seL4_NotEnoughMemory;
    err = aos_x86_guest_objects_retype(object_pool, seL4_CapInitThreadCNode, objects, cpu_pool, ap_pool);
    if (err != seL4_NoError) return err;
    (void)cap_acct_record(object_pool,cpu_pool,seL4_UntypedObject,pd_index,pd->name);
    (void)cap_acct_record(object_pool,ap_pool,seL4_UntypedObject,pd_index,pd->name);
    for (unsigned i = 0u; i < AOS_X86_GUEST_OBJECT_COUNT; i++)
        (void)cap_acct_record(i==0u ? cpu_pool : i==6u ? ap_pool : object_pool, objects[i],
            aos_x86_guest_object_type(i), pd_index, pd->name);
    const seL4_Word attr = seL4_X86_EPT_Default_VMAttributes;
    seL4_CPtr guest_asid_pool = seL4_CapNull;
    err = create_guest_asid_pool(&guest_asid_pool);
    if (err != seL4_NoError) return err;
    err = aos_x86_guest_objects_map(guest_asid_pool, objects);
    if (err != seL4_NoError) return err;

    _Static_assert(seL4_ARCH_LargePageBits == AOS_GUEST_RAM_FRAME_BITS,
                   "x86 RAM pool must contain exactly one large frame");
    _Static_assert(AOS_X86_FIRMWARE_BYTES ==
                   (AOS_X86_GUEST_ROM_FRAMES << AOS_GUEST_RAM_FRAME_BITS),
                   "ROM pool count must cover the firmware exactly");
    const seL4_Word page_bytes = 1u << AOS_GUEST_RAM_FRAME_BITS;
    const unsigned ram_frames = AOS_X86_FIRMWARE_RAM / page_bytes;
    /* Root initializes private guest frames through one temporary mapping.
     * ROM has no guest write permission. No host device or MMIO is mapped. */
    for (unsigned i = 0u; i < (AOS_X86_FIRMWARE_RAM + AOS_X86_FIRMWARE_BYTES) / page_bytes; i++) {
        seL4_CPtr frame, pool;
        seL4_CPtr pool_slot = aos_x86_guest_memory_pool_slot(ram_frames, i);
        if (!pool_slot) return seL4_RangeError;
        const seL4_Word offset = (seL4_Word)i * page_bytes;
        const int rom = offset >= AOS_X86_FIRMWARE_RAM;
        const seL4_Word rom_offset = rom ? offset - AOS_X86_FIRMWARE_RAM : 0u;
        const seL4_Word gpa = rom ? AOS_X86_FIRMWARE_BASE + rom_offset : offset;
        err = ut_alloc_cap(seL4_UntypedObject, AOS_GUEST_RAM_FRAME_BITS, &pool);
        if (err != seL4_NoError) return err;
        frame = ut_alloc_slot();
        if (frame == seL4_CapNull) return seL4_NotEnoughMemory;
        err = aos_x86_guest_frame_retype(pool, seL4_CapInitThreadCNode, frame);
        if (err != seL4_NoError) return err;
        (void)cap_acct_record(pool, frame, seL4_X86_LargePageObject, pd_index, pd->name);
        err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, frame, 0x70000000u);
        if (err != seL4_NoError) return err;
        volatile uint8_t *dst = (volatile uint8_t *)0x70000000u;
        for (seL4_Word n = 0u; n < page_bytes; n++) {
            dst[n] = rom ? _binary_x86_firmware_bin_start[rom_offset + n] : 0u;
        }
        AGENTOS_MEMORY_FENCE();
        err = seL4_X86_Page_Unmap(frame);
        if (err != seL4_NoError) return err;
        /* VMM owns private guest RAM for emulated I/O and may inspect ROM.
         * ROM stays read-only. It gets no host-device mapping. */
        seL4_CPtr copy = ut_alloc_slot();
        if (copy == seL4_CapNull) return seL4_NotEnoughMemory;
        err = seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, 64u,
                              seL4_CapInitThreadCNode, frame, 64u,
                              seL4_CapRights_new(0u, 0u, 1u, !rom));
        if (err != seL4_NoError) return err;
        (void)cap_acct_record(frame, copy, seL4_X86_LargePageObject, pd_index, pd->name);
        err = pd_vspace_map_device_frame(vmm_vspace, copy,
                rom ? AOS_X86_FIRMWARE_ROM_VA + rom_offset : AOS_X86_FIRMWARE_RAM_VA + offset);
        if (err != seL4_NoError) return err;
        err = seL4_X86_Page_MapEPT(frame, objects[1], gpa,
                                   rom ? seL4_CapRights_new(0u, 0u, 1u, 0u) : seL4_AllRights, attr);
        if (err != seL4_NoError) return err;
        err = seL4_CNode_Move(pd_cnode, pool_slot, pd->cnode_size_bits,
            seL4_CapInitThreadCNode, pool, 64u);
        if (err != seL4_NoError) return err;
    }
    const seL4_CPtr sources[] = {pd_cnode, vmm_vspace, objects[1], vmm_tcb};
    const seL4_Word slots[] = {AOS_GUEST_RAM_SELF_CNODE,
        AOS_GUEST_RAM_VMM_VSPACE, AOS_GUEST_RAM_GUEST_VSPACE, AOS_X86_VMM_SELF_TCB_CAP};
    for (unsigned i = 0; i < sizeof(sources) / sizeof(sources[0]); i++) {
        err = seL4_CNode_Copy(pd_cnode, slots[i], pd->cnode_size_bits,
            seL4_CapInitThreadCNode, sources[i], 64u, seL4_AllRights);
        if (err != seL4_NoError) return err;
    }
    dbg_puts("[rt] x86 private RAM and ROM pools delegated to owning VMM\n");
    const unsigned queue_owner = pd_is_secondary_guest_vmm(pd) ? 1u : 0u;
    unsigned queue_count = AOS_GUEST_QUEUE_INPUT;
#ifdef AGENTOS_GUEST_INPUT
    queue_count = AOS_GUEST_QUEUE_POOL_COUNT;
#endif
    for (unsigned kind = 0; kind < queue_count; kind++) {
        seL4_CPtr *pool = &g_guest_queue_pools[queue_owner][kind];
        if (*pool == seL4_CapNull) return seL4_InvalidCapability;
        err = seL4_CNode_Move(pd_cnode, AOS_GUEST_QUEUE_POOL_BASE + kind,
            pd->cnode_size_bits, seL4_CapInitThreadCNode, *pool, 64u);
        if (err != seL4_NoError) return err;
        *pool = seL4_CapNull;
    }
    dbg_puts("[rt] x86 private device queue pools delegated to owning VMM\n");
#ifdef AGENTOS_GUEST_GRAPHICS
    for (unsigned index = 0; index < AOS_GUEST_GRAPHICS_POOL_COUNT; index++) {
        seL4_CPtr *pool = &g_guest_graphics_pools[queue_owner][index];
        if (*pool == seL4_CapNull) return seL4_InvalidCapability;
        err = seL4_CNode_Move(pd_cnode, AOS_GUEST_GRAPHICS_POOL_BASE + index,
            pd->cnode_size_bits, seL4_CapInitThreadCNode, *pool, 64u);
        if (err != seL4_NoError) return err;
        *pool = seL4_CapNull;
    }
    dbg_puts("[rt] x86 private graphics pools delegated to owning VMM\n");
#endif
    err = seL4_CNode_Move(pd_cnode, AOS_X86_GUEST_ASID_POOL_CAP,
        (uint8_t)pd->cnode_size_bits, seL4_CapInitThreadCNode, guest_asid_pool, 64u);
    if (err != seL4_NoError) return err;
    err = seL4_X86_VCPU_SetTCB(objects[0], vmm_tcb);
    if (err != seL4_NoError) return err;
    err = seL4_TCB_SetEPTRoot(vmm_tcb, objects[1]);
    if (err != seL4_NoError) return err;
    err = seL4_CNode_Copy(pd_cnode, AOS_GUEST_VCPU_CAP_BASE,
                          (uint8_t)pd->cnode_size_bits, seL4_CapInitThreadCNode,
                          objects[0], 64u, seL4_AllRights);
    if (err != seL4_NoError) return err;
    err = seL4_CNode_Move(pd_cnode,AOS_X86_VCPU_POOL_CAP,
        (uint8_t)pd->cnode_size_bits,seL4_CapInitThreadCNode,cpu_pool,64u);
    if (err != seL4_NoError) return err;
    err=seL4_X86_VCPU_SetTCB(objects[6],runners->tcb[1]);
    if (err!=seL4_NoError) return err;
    err=seL4_TCB_SetEPTRoot(runners->tcb[1],objects[1]);
    if (err!=seL4_NoError) return err;
    err=seL4_CNode_Copy(pd_cnode,AOS_GUEST_VCPU_CAP_BASE+1u,pd->cnode_size_bits,
        seL4_CapInitThreadCNode,objects[6],64u,seL4_AllRights);
    if (err!=seL4_NoError) return err;
    err=seL4_CNode_Copy(pd_cnode,AOS_X86_AP_RUNNER_TCB_CAP,pd->cnode_size_bits,
        seL4_CapInitThreadCNode,runners->tcb[1],64u,seL4_AllRights);
    if (err!=seL4_NoError) return err;
    err=seL4_CNode_Move(pd_cnode,AOS_X86_AP_VCPU_POOL_CAP,pd->cnode_size_bits,
        seL4_CapInitThreadCNode,ap_pool,64u);
    if (err!=seL4_NoError) return err;
    err = seL4_CNode_Move(pd_cnode, AOS_X86_GUEST_OBJECT_POOL_CAP,
        (uint8_t)pd->cnode_size_bits, seL4_CapInitThreadCNode, object_pool, 64u);
    if (err != seL4_NoError) return err;
    dbg_puts("[rt] x86 private VCPU and EPT pool delegated to owning VMM\n");
    dbg_puts("[rt] x86 VMX EPT proof provisioned\n");
    dbg_puts("[rt] x86 OVMF private RAM and read-only ROM provisioned\n");
    return seL4_NoError;
}
#endif

static seL4_Error setup_x86_vtx_proof(const pd_desc_t *pd, uint32_t pd_index,
                                      seL4_CPtr pd_cnode, seL4_CPtr vmm_tcb,
                                      seL4_CPtr vmm_vspace)
{
#ifdef AGENTOS_X86_FIRMWARE_RESET
    return setup_x86_firmware(pd, pd_index, pd_cnode, vmm_tcb, vmm_vspace);
#endif
    seL4_CPtr vcpu = seL4_CapNull;
    seL4_CPtr ept_pml4 = seL4_CapNull;
    seL4_CPtr ept_pdpt = seL4_CapNull;
    seL4_CPtr ept_pd = seL4_CapNull;
    seL4_CPtr ept_pt = seL4_CapNull;
    seL4_CPtr guest_page = seL4_CapNull;
    seL4_CPtr guest_pml4 = seL4_CapNull;
    seL4_CPtr guest_pdpt = seL4_CapNull;
    seL4_CPtr guest_pd = seL4_CapNull;
    seL4_CPtr guest_pt = seL4_CapNull;
    /* The EPT wire value is unchanged; SDK 2.3 corrects the syscall's enum
     * type from ordinary VM attributes to EPT attributes. */
    const seL4_Word ept_attr = seL4_X86_EPT_Default_VMAttributes;

    if (!pd_is_guest_vmm(pd) || pd->self_svc_id != SVC_ID_GUEST_VMM_PRIMARY) {
        return seL4_InvalidArgument;
    }
    if (pd->cnode_size_bits < 10u) {
        return seL4_InvalidArgument;
    }

    seL4_Error err = ut_alloc_cap(seL4_X86_VCPUObject, 0u, &vcpu);
    if (err != seL4_NoError) return err;
    err = ut_alloc_cap(seL4_X86_EPTPML4Object, 0u, &ept_pml4);
    if (err != seL4_NoError) return err;
    err = ut_alloc_cap(seL4_X86_EPTPDPTObject, 0u, &ept_pdpt);
    if (err != seL4_NoError) return err;
    err = ut_alloc_cap(seL4_X86_EPTPDObject, 0u, &ept_pd);
    if (err != seL4_NoError) return err;
    err = ut_alloc_cap(seL4_X86_EPTPTObject, 0u, &ept_pt);
    if (err != seL4_NoError) return err;
    err = ut_alloc_cap(seL4_X86_4K, 0u, &guest_page);
    if (err != seL4_NoError) return err;
    err = ut_alloc_cap(seL4_X86_4K, 0u, &guest_pml4);
    if (err != seL4_NoError) return err;
    err = ut_alloc_cap(seL4_X86_4K, 0u, &guest_pdpt);
    if (err != seL4_NoError) return err;
    err = ut_alloc_cap(seL4_X86_4K, 0u, &guest_pd);
    if (err != seL4_NoError) return err;
    err = ut_alloc_cap(seL4_X86_4K, 0u, &guest_pt);
    if (err != seL4_NoError) return err;

    err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, guest_page,
                                     0x60000000u);
    if (err != seL4_NoError) return err;
    volatile uint8_t *guest_code = (volatile uint8_t *)0x60000000u;
    for (uint32_t i = 0u; i < 4096u; i++) {
        guest_code[i] = 0u;
    }
    guest_code[0] = 0xf4u; /* HLT */
#ifdef AGENTOS_X86_GUEST_FAULT_PROOF
    extern const uint8_t _binary_x86_fault_guest_bin_start[], _binary_x86_fault_guest_bin_end[];
    size_t fault_bytes=(size_t)(_binary_x86_fault_guest_bin_end-_binary_x86_fault_guest_bin_start);
    if (!fault_bytes || fault_bytes>4096u) return seL4_InvalidArgument;
    for (size_t i=0;i<fault_bytes;i++) guest_code[i]=_binary_x86_fault_guest_bin_start[i];
#endif
    AGENTOS_MEMORY_FENCE();
    err = seL4_X86_Page_Unmap((seL4_X86_Page)guest_page);
    if (err != seL4_NoError) return err;
    const struct {
        seL4_CPtr page;
        seL4_Word entry;
    } page_tables[] = {
        { guest_pml4, AOS_X86_VTX_GUEST_PDPT_GPA | 3u },
        { guest_pdpt, AOS_X86_VTX_GUEST_PD_GPA | 3u },
        { guest_pd, AOS_X86_VTX_GUEST_PT_GPA | 3u },
        { guest_pt, AOS_X86_VTX_GUEST_RIP | 3u },
    };
    for (uint32_t i = 0u; i < sizeof(page_tables) / sizeof(page_tables[0]); i++) {
        err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace,
                                         page_tables[i].page, 0x60000000u);
        if (err != seL4_NoError) return err;
        volatile seL4_Word *entries = (volatile seL4_Word *)0x60000000u;
        for (uint32_t j = 0u; j < 512u; j++) {
            entries[j] = 0u;
        }
        entries[i == 3u ? 1u : 0u] = page_tables[i].entry;
        AGENTOS_MEMORY_FENCE();
        err = seL4_X86_Page_Unmap((seL4_X86_Page)page_tables[i].page);
        if (err != seL4_NoError) return err;
    }

    err = seL4_X86_ASIDPool_Assign((seL4_X86_ASIDPool)seL4_CapInitThreadASIDPool,
                                   ept_pml4);
    if (err != seL4_NoError) return err;
    err = seL4_X86_EPTPDPT_Map(ept_pdpt, ept_pml4, 0u, ept_attr);
    if (err != seL4_NoError) return err;
    err = seL4_X86_EPTPD_Map(ept_pd, ept_pml4, 0u, ept_attr);
    if (err != seL4_NoError) return err;
    err = seL4_X86_EPTPT_Map(ept_pt, ept_pml4, 0u, ept_attr);
    if (err != seL4_NoError) return err;
    err = seL4_X86_Page_MapEPT(guest_page, ept_pml4, AOS_X86_VTX_GUEST_RIP,
                               seL4_AllRights, ept_attr);
    if (err != seL4_NoError) return err;
    err = seL4_X86_Page_MapEPT(guest_pml4, ept_pml4,
                               AOS_X86_VTX_GUEST_PML4_GPA,
                               seL4_AllRights, ept_attr);
    if (err != seL4_NoError) return err;
    err = seL4_X86_Page_MapEPT(guest_pdpt, ept_pml4,
                               AOS_X86_VTX_GUEST_PDPT_GPA,
                               seL4_AllRights, ept_attr);
    if (err != seL4_NoError) return err;
    err = seL4_X86_Page_MapEPT(guest_pd, ept_pml4, AOS_X86_VTX_GUEST_PD_GPA,
                               seL4_AllRights, ept_attr);
    if (err != seL4_NoError) return err;
    err = seL4_X86_Page_MapEPT(guest_pt, ept_pml4, AOS_X86_VTX_GUEST_PT_GPA,
                               seL4_AllRights, ept_attr);
    if (err != seL4_NoError) return err;

    err = seL4_X86_VCPU_SetTCB((seL4_X86_VCPU)vcpu, (seL4_TCB)vmm_tcb);
    if (err != seL4_NoError) return err;
    err = seL4_TCB_SetEPTRoot((seL4_TCB)vmm_tcb, ept_pml4);
    if (err != seL4_NoError) return err;
    err = seL4_CNode_Copy(pd_cnode, AOS_GUEST_VCPU_CAP_BASE,
                          (uint8_t)pd->cnode_size_bits,
                          seL4_CapInitThreadCNode, vcpu, 64u, seL4_AllRights);
    if (err != seL4_NoError) return err;

    (void)cap_acct_record(seL4_CapNull, vcpu, seL4_X86_VCPUObject,
                          pd_index, pd->name);
    (void)cap_acct_record(seL4_CapNull, ept_pml4, seL4_X86_EPTPML4Object,
                          pd_index, pd->name);
    (void)cap_acct_record(seL4_CapNull, ept_pdpt, seL4_X86_EPTPDPTObject,
                          pd_index, pd->name);
    (void)cap_acct_record(seL4_CapNull, ept_pd, seL4_X86_EPTPDObject,
                          pd_index, pd->name);
    (void)cap_acct_record(seL4_CapNull, ept_pt, seL4_X86_EPTPTObject,
                          pd_index, pd->name);
    (void)cap_acct_record(seL4_CapNull, guest_page, seL4_X86_4K,
                          pd_index, pd->name);
    (void)cap_acct_record(seL4_CapNull, guest_pml4, seL4_X86_4K,
                          pd_index, pd->name);
    (void)cap_acct_record(seL4_CapNull, guest_pdpt, seL4_X86_4K,
                          pd_index, pd->name);
    (void)cap_acct_record(seL4_CapNull, guest_pd, seL4_X86_4K,
                          pd_index, pd->name);
    (void)cap_acct_record(seL4_CapNull, guest_pt, seL4_X86_4K,
                          pd_index, pd->name);
    dbg_puts("[rt] x86 VMX EPT proof provisioned\n");
    return seL4_NoError;
}
#endif

#ifdef AGENTOS_PC99_MARKER
#include "pc99_marker.h"
#ifdef AGENTOS_PC99_IPC
#include "contracts/pc99_ipc.h"
#define AOS_PC99_MARKER_COUNT PC99_DOMAIN_COUNT
#ifdef AGENTOS_PC99_SURVIVE
#include "pc99_survivor.h"
#ifdef AGENTOS_PC99_ADMIT
#include "pc99_admit.h"
#endif
#ifdef AGENTOS_PC99_RECYCLE
#include "pc99_recycle.h"
#define PC99_BAR_WIDTH 4u
#else
#define PC99_BAR_WIDTH 8u
#endif
#define PC99_REPORT_REPLY 1
#elif defined(AGENTOS_PC99_REVOKE)
#define PC99_BAR_WIDTH 16u
#define PC99_REPORT_REPLY 1
#else
#define PC99_BAR_WIDTH 32u
#define PC99_REPORT_REPLY 0
#endif
#else
#define AOS_PC99_MARKER_COUNT 5u
#define PC99_BAR_WIDTH 64u
#endif

static bool pc99_mark(const seL4_BootInfo *bi)
{
    pc99_fb_t fb = {0};
    if (!pc99_scanout((const uint8_t *)bi + seL4_BootInfoFrameSize, bi->extraLen,
                      SEL4_BOOTINFO_HEADER_X86_FRAMEBUFFER, &fb)) return false;

    for (uint32_t offset = 0; offset < 16 * fb.pitch; offset += 4096) {
        seL4_CPtr cap;
        if (ut_alloc_device_cap_typed(fb.addr + offset, seL4_ARM_SmallPageObject,
                                      12, &cap) != seL4_NoError) return false;
        seL4_ARCH_Page_GetAddress_t pa = seL4_ARCH_Page_GetAddress(cap);
        if (pa.error != seL4_NoError || pa.paddr != fb.addr + offset) return false;
        if (pd_vspace_map_uncached_device_frame(seL4_CapInitThreadVSpace, cap,
                                                RT_VQ_SCRATCH_VA) != seL4_NoError) return false;
        volatile uint32_t *pixels = (volatile uint32_t *)RT_VQ_SCRATCH_VA;
        for (uint32_t i = 0; i < 1024 && offset + 4 * i < 16 * fb.pitch; ++i) {
            uint32_t x = ((offset + 4 * i) % fb.pitch) / 4;
            if (x < 512) pixels[i] = (x / PC99_BAR_WIDTH) % 2 ? 0xffffff : 0x00ff00;
        }
        if (seL4_ARCH_Page_Unmap(cap) != seL4_NoError) return false;
    }
    return true;
}
#endif

void root_task_main(const seL4_BootInfo *bi)
{
#ifdef AGENTOS_PC99_MARKER
    unsigned started = 0;
#ifdef AGENTOS_PC99_IPC
    seL4_CPtr report = seL4_CapNull, reporter = seL4_CapNull;
    seL4_CPtr client_cnode = seL4_CapNull;
#ifdef AGENTOS_PC99_SURVIVE
    pc99_survivor_t survivor = {0};
#ifdef AGENTOS_PC99_RECYCLE
    pc99_cycle_t cycle = {0};
#endif
#endif
#endif
#endif
    /*
     * seL4 sets bi->ipcBuffer = ui_v_reg_end (the raw end of the ELF's virtual
     * address region) WITHOUT rounding down to a page boundary first — the same
     * pattern as bi_frame_vptr (fixed in _rt_start).  The IPC buffer FRAME is
     * mapped at floor(bi->ipcBuffer, PAGE_SIZE); the seL4_IPCBuffer struct is at
     * offset 0 within that frame.  Using the unaligned value shifts every
     * caps_or_badges / msg write by the misaligned offset (e.g. 0x268), so the
     * kernel reads stale zeros from the IPC buffer and reports
     * "Untyped Retype: Destination cap invalid or read-only" for every Retype
     * call that passes an extra cap.
     */
    seL4_IPCBuffer *ipc_buf =
        (seL4_IPCBuffer *)((seL4_Word)bi->ipcBuffer & ~(seL4_Word)0xFFF);
    seL4_SetIPCBuffer(ipc_buf);

    /*
     * ── Step 0a: untyped allocator and the platform debug console ─────────
     *
     * These two run BEFORE the Step 0b trust-anchor check, and the ordering
     * is deliberate. Neither consults, depends on, or is protected by the
     * trust anchor: ut_alloc_init() only reads BootInfo's untyped list, and
     * platform_debug_init() only claims the console the refusal needs in
     * order to be audible. Nothing is spawned, mapped for a PD, or granted
     * here, so Step 0b still runs strictly before any protection domain
     * exists -- which is the property it was placed early for.
     *
     * What this buys: on x86_64, platform_debug_init() issues the COM1 I/O
     * port cap, so dbg_puts() is LIVE by the time Step 0b runs and a refusal
     * there PRINTS. That turns the key-less-gating-tier case from an
     * absence assertion into a positive one on x86_64 (see
     * --trust-anchor-probe 4 in xtask/src/cmd_test.rs).
     *
     * On AArch64 and RISC-V platform_debug_init() is a no-op returning 0 --
     * their UARTs need a device untyped retyped into a frame and mapped,
     * which is Step 3.5 -- so Step 0b stays silent there and probe 4 keeps
     * its weaker absence shape on those two boards.
     */
    ut_alloc_init(bi);
    seL4_Word pre_reserved_slots = platform_debug_init();

    /* ── Step 0b: Announce the trust anchor tier (T10) ────────────────────── */
    if (!boot_init_trust_anchor()) {
        return;
    }

    /* Read TPIDR_EL0 on AArch64; other architectures leave this diagnostic 0. */
#if defined(__aarch64__)
    seL4_Word tpidr_val;
    __asm__ volatile("mrs %0, tpidr_el0" : "=r"(tpidr_val));
#else
    seL4_Word tpidr_val = 0u;
#endif

    dbg_puts("[rt] root_task_main: bi=");
    dbg_hex((seL4_Word)bi);
    dbg_puts(" ipcBuffer=");
    dbg_hex((seL4_Word)bi->ipcBuffer);
    dbg_puts(" ipc_buf=");
    dbg_hex((seL4_Word)ipc_buf);
    dbg_puts(" TPIDR_EL0=");
    dbg_hex(tpidr_val);
    dbg_puts(" extraLen=");
    dbg_hex(bi->extraLen);
    dbg_puts("\n");

    dbg_puts("[rt] empty.start=");
    dbg_hex(bi->empty.start);
    dbg_puts(" empty.end=");
    dbg_hex(bi->empty.end);
    dbg_puts("\n");
    dbg_puts("[rt] untyped.start=");
    dbg_hex(bi->untyped.start);
    dbg_puts(" untyped.end=");
    dbg_hex(bi->untyped.end);
    dbg_puts("\n");
    dbg_puts("[rt] cnodeSizeBits=");
    dbg_hex(bi->initThreadCNodeSizeBits);
#ifdef CONFIG_KERNEL_MCS
    dbg_puts(" nodes=");
    dbg_hex(bi->numNodes);
    dbg_puts(" schedcontrol=");
    dbg_hex(bi->schedcontrol.start);
    dbg_puts("..");
    dbg_hex(bi->schedcontrol.end);
#endif
    dbg_puts("\n");

    dbg_puts("[rt] ut_alloc_init ok\n");

    /*
     * Set the static cap slot base to bi->empty.start (the first truly-free
     * slot) and reserve static slots for per-PD objects and the EP pool so
     * that subsequent ut_alloc_cap() calls start AFTER them.
     */
    g_cap_base = ut_free_slot_base() + pre_reserved_slots;
    ut_advance_slot_cursor((seL4_Word)SYSTEM_MAX_PDS * SLOTS_PER_PD + EP_POOL_SIZE);
    dbg_puts("[rt] g_cap_base=");
    dbg_hex(g_cap_base);
    dbg_puts(" slot_cur_after_advance=");
    dbg_hex(g_cap_base + (seL4_Word)SYSTEM_MAX_PDS * SLOTS_PER_PD + EP_POOL_SIZE);
    dbg_puts("\n");

    /* ── Step 2: Initialise capability accounting ─────────────────────────── */
    cap_acct_init(bi);
    dbg_puts("[rt] cap_acct_init ok\n");

    /* ── Step 3: Initialise endpoint pool ─────────────────────────────────── */
    /*
     * Reserve EP_POOL_SIZE slots starting immediately after the per-PD
     * object slots.  The endpoint pool has a known base so that IPC buffer
     * frame slots (allocated past the EP pool) do not collide with it.
     */
    ep_alloc_init(seL4_CapInitThreadCNode, EP_POOL_BASE, EP_POOL_SIZE);
    dbg_puts("[rt] ep_alloc_init ok\n");

    /* ── Step 3.5: Map platform debug output ──────────────────────────────── */
#if defined(__x86_64__)
    dbg_puts("[rt] x86 COM1 debug output active\n");
#else
    /* Map PL011 UART MMIO for direct boot output. */
    /*
     * Retype the QEMU virt PL011 device untyped (PA 0x09000000) into a 4 KB
     * frame cap in the root task's CNode, then map it at AGENTOS_UART_VA in
     * the root task's VSpace.  After this, dbg_puts writes directly to the
     * PL011 data register, bypassing seL4_DebugPutChar (which is a no-op in
     * the release kernel).
     */
    {
        seL4_Error uart_err = ut_alloc_device_cap(AGENTOS_UART_PA, &g_uart_frame_cap);
        if (uart_err == seL4_NoError) {
            uart_err = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace,
                                                   g_uart_frame_cap,
                                                   AGENTOS_UART_VA);
            if (uart_err == seL4_NoError) {
#if defined(__riscv)
                g_uart_thr = (volatile uint8_t *)(AGENTOS_UART_VA + 0x00u);
                g_uart_lsr = (volatile uint8_t *)(AGENTOS_UART_VA + 0x05u);
#else
                g_uart_dr = (volatile uint32_t *)(AGENTOS_UART_VA + 0x00u);
                g_uart_fr = (volatile uint32_t *)(AGENTOS_UART_VA + 0x18u);
#endif
            }
        }
    }
#if defined(__riscv)
    dbg_puts("[rt] UART mapped, direct NS16550 output active\n");
#else
    dbg_puts("[rt] UART mapped, direct PL011 output active\n");
#endif
#endif  /* !__x86_64__ */

    {
        seL4_Error serial_shmem_err = ut_alloc_cap(seL4_ARM_SmallPageObject,
                                                   0u,
                                                   &g_serial_shmem_frame_cap);
        dbg_puts("[rt] serial transfer frame cap err=");
        dbg_hex((seL4_Word)serial_shmem_err);
        dbg_puts("\n");
    }

#if defined(__aarch64__)
    /*
     * GICv2 virtual CPU interface — an AArch64-only device.  The consumer
     * (the guest-VMM mapping in the PD start loop) is already
     * `#if defined(__aarch64__)`; the producer must match.  Left arch-blind
     * this "succeeds" on RISC-V, where 0x08040000 happens to fall inside a
     * device untyped, printing `err=0` for a frame no architecture there
     * has a GIC behind.
     */
    {
        seL4_Error gic_err = ut_alloc_device_cap(GIC_VCPU_IF_PA,
                                                 &g_gic_vcpu_frame_cap);
        dbg_puts("[rt] GIC vCPU frame cap err=");
        dbg_hex((seL4_Word)gic_err);
        dbg_puts(" cap=");
        dbg_hex((seL4_Word)g_gic_vcpu_frame_cap);
        dbg_puts("\n");
    }
#endif

    /*
     * cc_pd's host virtio-serial page, and only cc_pd's: the single consumer
     * of g_virtio_mmio_frame_cap is the CC transport provisioning below.
     * VIRTIO_MMIO_PAGE_PA is an AArch64-virt address, and on RISC-V it lands
     * inside an unrelated device untyped and retypes successfully -- a frame
     * of nothing, charged against that untyped's watermark. riscv64 has no
     * cc_pd (no guest to control; see src/system_desc_riscv64.c), so do not
     * take it there.
     */
#if !defined(__riscv)
    {
        seL4_Error virtio_err = ut_alloc_device_cap(VIRTIO_MMIO_PAGE_PA,
                                                    &g_virtio_mmio_frame_cap);
        dbg_puts("[rt] virtio-mmio frame cap err=");
        dbg_hex((seL4_Word)virtio_err);
        dbg_puts(" cap=");
        dbg_hex((seL4_Word)g_virtio_mmio_frame_cap);
        dbg_puts("\n");
    }
#endif

/*
 * Host device provisioning for the two architectures whose drivers own a
 * virtio-mmio transport directly (x86_64 discovers the same devices over PCI
 * below).  RISC-V differs from AArch64 only in the physical addresses, which
 * AOS_HOST_{BLK,NET}_MMIO_PA already resolve.
 */
#if defined(__aarch64__) || defined(__riscv)
#if defined(__riscv)
    /*
     * Allocation order is load-bearing here, and only on RISC-V.
     *
     * seL4 hands out device untypeds with a bump watermark, and QEMU virt
     * RISC-V exposes its whole 0x10000000 device region as ONE untyped, so
     * every retype in it must go in ascending physical address.  The host
     * NIC (0x10002000, virtio-mmio-bus.1) sits below the host block
     * transport (0x10003000, virtio-mmio-bus.2),
     * so taking block first moved the watermark past the NIC and the NIC
     * retype then failed with seL4_InvalidArgument -- net_pd got no MMIO
     * and never started.  AArch64 virt's block page (0x0A001000) is already
     * below its NIC page (0x0A002000), so its original order is kept below,
     * unchanged.
     */
    {
        seL4_Error net_err =
            ut_alloc_device_cap(AOS_HOST_NET_MMIO_PA,
                                &g_host_net_mmio_frame_cap);
        dbg_puts("[rt] host net virtio-mmio frame cap err=");
        dbg_hex((seL4_Word)net_err);
        dbg_puts(" cap=");
        dbg_hex((seL4_Word)g_host_net_mmio_frame_cap);
        dbg_puts("\n");
    }
#endif
    {
        seL4_Error blk_err =
            ut_alloc_device_cap(AOS_HOST_BLK_MMIO_PA,
                                &g_host_blk_mmio_frame_cap);
        dbg_puts("[rt] host blk virtio-mmio frame cap err=");
        dbg_hex((seL4_Word)blk_err);
        dbg_puts(" cap=");
        dbg_hex((seL4_Word)g_host_blk_mmio_frame_cap);
        dbg_puts("\n");
        if (blk_err == seL4_NoError) {
            blk_err = pd_vspace_map_device_frame(
                seL4_CapInitThreadVSpace, g_host_blk_mmio_frame_cap,
                RT_VQ_SCRATCH_VA);
            if (blk_err == seL4_NoError) {
                volatile uint32_t *blk_regs =
                    (volatile uint32_t *)RT_VQ_SCRATCH_VA;
                dbg_puts("[rt] host blk magic=");
                dbg_hex((seL4_Word)blk_regs[0]);
                dbg_puts(" version=");
                dbg_hex((seL4_Word)blk_regs[1]);
                dbg_puts(" device=");
                dbg_hex((seL4_Word)blk_regs[2]);
                dbg_puts("\n");
                seL4_ARCH_Page_Unmap(g_host_blk_mmio_frame_cap);
            }
        }
    }

    if (allocate_block_dma(NULL) != seL4_NoError) {
        dbg_puts("[rt] block DMA allocation failed; refusing startup\n");
        return;
    }

#if !defined(__riscv)
    {
        seL4_Error net_err =
            ut_alloc_device_cap(AOS_HOST_NET_MMIO_PA,
                                &g_host_net_mmio_frame_cap);
        dbg_puts("[rt] host net virtio-mmio frame cap err=");
        dbg_hex((seL4_Word)net_err);
        dbg_puts(" cap=");
        dbg_hex((seL4_Word)g_host_net_mmio_frame_cap);
        dbg_puts("\n");
    }
#endif

    if (allocate_network_dma(NULL) != seL4_NoError) {
        dbg_puts("[rt] network DMA allocation failed; refusing startup\n");
        return;
    }

    {
        /*
         * No MMIO frame is provisioned for entropy_pd on this machine:
         * QEMU virt has no virtio-mmio slot left to give it (every one of
         * the 32 is already owned -- see
         * services/entropy-service/entropy_svc.c and docs/TCB.md), and a
         * physical address outside that aperture is not a safe substitute
         * either -- reading genuinely unbacked physical memory was tried
         * and reliably wedged the reading thread instead of faulting
         * cleanly. entropy_mmio_vaddr therefore stays 0 in entropy_pd,
         * which its own init code treats as "no device frame provisioned"
         * and reports AOS_ENTROPY_ERR_UNAVAILABLE without touching memory
         * that isn't there. Only the private queue/data frame below is
         * allocated.
         */
        seL4_Error entropy_q_err = allocate_entropy_queue();
        dbg_puts("[rt] entropy queue frame allocation err=");
        dbg_hex((seL4_Word)entropy_q_err);
        dbg_puts("\n");
    }
#endif

    /*
     * The second host block transport, which only AArch64 virt has in this
     * tree (AGENTOS_HOST_SECONDARY_BLK_PAGE_PRESENT): QEMU virt RISC-V
     * decodes only the first 0x200 bytes of each 4 KiB virtio-mmio page, so
     * AArch64's slot-24..31 shared page has no RISC-V counterpart, and
     * x86_64 discovers its media over PCI. Leaving this producer arch-blind
     * made it retype whatever device untyped happened to cover the AArch64
     * physical address elsewhere — the arch-blind pattern the GIC vCPU frame
     * cap had — and hand virtio_blk a frame of nothing.
     */
#if defined(__aarch64__)
    {
        seL4_Error v31_err =
            ut_alloc_device_cap(AGENTOS_HOST_SECONDARY_BLK_PAGE_PA,
                                &g_host_secondary_blk_mmio_frame_cap);
        dbg_puts("[rt] host secondary block page cap err=");
        dbg_hex((seL4_Word)v31_err);
        dbg_puts(" cap=");
        dbg_hex((seL4_Word)g_host_secondary_blk_mmio_frame_cap);
        dbg_puts("\n");
    }
#endif

    /* Temporary: dump device untypeds to diagnose UART1 frame allocation */
    {
        uint32_t n = (uint32_t)(bi->untyped.end - bi->untyped.start);
        for (uint32_t i = 0u; i < n; i++) {
            const seL4_UntypedDesc *d = &bi->untypedList[i];
            if (d->isDevice) {
                dbg_puts("[rt] devUT pa="); dbg_hex(d->paddr);
                dbg_puts(" sz="); dbg_hex(1UL << d->sizeBits);
                dbg_puts("\n");
            }
        }
    }

    /* ── Step 3.6: Allocate global fault endpoint for all PDs ────────────── */
    seL4_CPtr g_fault_ep = seL4_CapNull;
    {
        seL4_Error fe = ut_alloc_cap(seL4_EndpointObject, 0u, &g_fault_ep);
        dbg_puts("[rt] fault_ep=");
        dbg_hex((seL4_Word)g_fault_ep);
        dbg_puts(" fe=");
        dbg_hex((seL4_Word)fe);
        dbg_puts("\n");
    }

#ifdef AGENTOS_CHILD_SPAWN_TEST
    /*
     * Child-spawn fault-handler installer (T6 Probe 2 provenance).
     *
     * g_child_spawn_fault_ep  — badged derivative of g_fault_ep, bearing
     *   AOS_CHILD_SPAWN_PROBE_BADGE. It lives ONLY here, in root's own
     *   CSpace, and is installed by root on the child's TCB. No PD ever
     *   holds a capability to g_fault_ep or to any derivative of it.
     * g_child_spawn_install_ep — a SEPARATE endpoint object. The parent
     *   holds a Send+Grant capability on this one and nothing else; a
     *   message sent on it can never appear in root's fault loop.
     * The reply object and receive slot are what let root answer the
     *   parent's seL4_Call and accept the one transferred capability.
     */
    seL4_CPtr g_child_spawn_fault_ep     = seL4_CapNull;
    seL4_CPtr g_child_spawn_install_ep   = seL4_CapNull;
    seL4_CPtr g_child_spawn_install_reply = seL4_CapNull;
    seL4_CPtr g_child_spawn_install_recv = seL4_CapNull;
#ifdef AGENTOS_CHILD_SHORT
    unsigned short_serial_count = 0u, short_parent_count = 0u;
#elif defined(AGENTOS_TRACE_BATCH)
    unsigned bound_parent = 0, bound_serial = 0, bound_collector = 0;
#ifdef AGENTOS_CHILD_REUSE_SC
    unsigned retained_children = 0;
#endif
#else
    unsigned normal_serial_count = 0u, normal_parent_count = 0u;
#endif
#endif

    const system_desc_t *sys = SYSTEM_DESC;
#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
    aos_virtio_pci_layout_t host_net_layout;
    unsigned host_net_stage = aos_x86_host_pci_discover(AOS_X86_HOST_NET, &host_net_layout);
    if (host_net_stage) {
        dbg_puts("[rt] x86 host network PCI discovery failed stage=");
        dbg_hex(host_net_stage);
        dbg_puts("\n");
        return;
    }
    aos_net_pci_info_t net_pci = {
        .magic = AOS_NET_PCI_INFO_MAGIC, .version = 1u,
        .notify_multiplier = host_net_layout.notify_multiplier,
    };
    for (unsigned r = 0; r < AOS_VIRTIO_PCI_REGIONS; r++) {
        dbg_puts("[rt] x86 host network region pa=");
        dbg_hex(host_net_layout.region[r].paddr);
        dbg_puts(" length=");
        dbg_hex(host_net_layout.region[r].length);
        dbg_puts("\n");
        net_pci.offset[r] = (uint32_t)(host_net_layout.region[r].paddr & 4095u);
        net_pci.length[r] = host_net_layout.region[r].length;
        if (net_pci.length[r] > 4096u - net_pci.offset[r]) {
            dbg_puts("[rt] network PCI capability exceeds mapped page; refusing startup\n");
            return;
        }
    }
    dbg_puts("[rt] x86 host network PCI discovery verified\n");
    aos_virtio_pci_layout_t host_block_layout[X86_HOST_BLOCK_COUNT];
    aos_blk_pci_set_t block_pci = {
        .magic = AOS_BLK_PCI_INFO_MAGIC, .version = 2u,
        .count = X86_HOST_BLOCK_COUNT,
    };
    for (unsigned media = 0; media < X86_HOST_BLOCK_COUNT; media++) {
        unsigned stage = aos_x86_host_pci_discover(media ?
            AOS_X86_HOST_SECONDARY_BLOCK : AOS_X86_HOST_BLOCK, &host_block_layout[media]);
        if (stage) {
            dbg_puts("[rt] x86 host block PCI discovery failed media=");
            dbg_hex(media);
            dbg_puts(" stage=");
            dbg_hex(stage);
            dbg_puts("\n");
            return;
        }
        aos_blk_pci_info_t *info = &block_pci.media[media];
        *info = (aos_blk_pci_info_t){.magic = AOS_BLK_PCI_INFO_MAGIC, .version = 1u,
            .notify_multiplier = host_block_layout[media].notify_multiplier};
        for (unsigned r = 0; r < AOS_VIRTIO_PCI_REGIONS; r++) {
            info->offset[r] = (uint32_t)(host_block_layout[media].region[r].paddr & 4095u);
            info->length[r] = host_block_layout[media].region[r].length;
        }
    }
    if (!aos_blk_pci_set_valid(&block_pci)) {
        dbg_puts("[rt] block PCI capability exceeds mapped page; refusing startup\n");
        return;
    }
    /* Device watermarks advance monotonically. Order all device pages across
     * both drivers, while refusing any page shared between device classes. */
#ifdef AGENTOS_X86_CC_PCI
    aos_virtio_pci_layout_t host_cc_layout;
    if (aos_x86_host_pci_discover(AOS_X86_HOST_CONSOLE, &host_cc_layout)) {
        dbg_puts("[rt] CC PCI discovery failed; refusing startup\n");
        return;
    }
    g_x86_cc_startup.dma.magic = CC_VIRTIO_STARTUP_MAGIC;
    g_x86_cc_startup.dma.version = CC_VIRTIO_STARTUP_PCI_VERSION;
    g_x86_cc_startup.notify_multiplier = host_cc_layout.notify_multiplier;
    for (unsigned r = 0; r < AOS_VIRTIO_PCI_REGIONS; r++) {
        g_x86_cc_startup.offset[r] = host_cc_layout.region[r].paddr & 4095u;
        g_x86_cc_startup.length[r] = host_cc_layout.region[r].length;
    }
#endif
    const aos_virtio_pci_layout_t *layouts[] = {&host_block_layout[0], &host_net_layout,
#ifdef AGENTOS_X86_SECONDARY_BLOCK
        &host_block_layout[1],
#endif
#ifdef AGENTOS_X86_CC_PCI
        &host_cc_layout,
#endif
    };
    seL4_CPtr *frames[] = {g_x86_blk_frames[0], g_x86_net_frames,
#ifdef AGENTOS_X86_SECONDARY_BLOCK
        g_x86_blk_frames[1],
#endif
#ifdef AGENTOS_X86_CC_PCI
        g_x86_cc_frames,
#endif
    };
    const unsigned devices = sizeof(layouts) / sizeof(layouts[0]);
    for (unsigned d = 0; d < devices; d++)
        for (unsigned e = d + 1; e < devices; e++)
            for (unsigned a = 0; a < AOS_VIRTIO_PCI_REGIONS; a++)
                for (unsigned b = 0; b < AOS_VIRTIO_PCI_REGIONS; b++)
                    if ((layouts[d]->region[a].paddr >> 12) ==
                        (layouts[e]->region[b].paddr >> 12)) {
                        dbg_puts("[rt] PCI device classes share a page; refusing startup\n");
                        return;
                    }
    for (unsigned allocation = 0; allocation < devices * AOS_VIRTIO_PCI_REGIONS; allocation++) {
        unsigned next = AOS_VIRTIO_PCI_REGIONS, owner = 0;
        uint64_t page = UINT64_MAX;
        for (unsigned d = 0; d < devices; d++) {
            for (unsigned r = 0; r < AOS_VIRTIO_PCI_REGIONS; r++) {
                uint64_t candidate = layouts[d]->region[r].paddr & ~UINT64_C(4095);
                if (!frames[d][r] && candidate < page) {
                    page = candidate;
                    next = r;
                    owner = d;
                }
            }
        }
        if (next == AOS_VIRTIO_PCI_REGIONS) break;
        if (ut_alloc_device_cap(page, &frames[owner][next]) != seL4_NoError) {
            dbg_puts("[rt] PCI device frame grant failed; refusing startup\n");
            return;
        }
        for (unsigned r = 0; r < AOS_VIRTIO_PCI_REGIONS; r++) {
            if ((layouts[owner]->region[r].paddr & ~UINT64_C(4095)) == page)
                frames[owner][r] = frames[owner][next];
        }
    }
    if (allocate_block_dma(&block_pci) != seL4_NoError) {
        dbg_puts("[rt] block DMA allocation failed; refusing startup\n");
        return;
    }
    dbg_puts("[rt] x86 host block PCI resources verified\n");
    if (allocate_network_dma(&net_pci) != seL4_NoError) {
        dbg_puts("[rt] network DMA allocation failed; refusing startup\n");
        return;
    }
#endif
    static aos_inspect_view_t inspect_view;
    seL4_CPtr inspect_cc_vspace = seL4_CapNull;
    seL4_CPtr inspect_operator_vspace = seL4_CapNull;
    inspect_view.flags = AOS_INSPECT_FLAG_BOOT | AOS_INSPECT_FLAG_PARTIAL |
                         AOS_INSPECT_FLAG_USED_LOWER_BOUND;
    /* T10: surface the trust anchor tier this image booted under in the
     * inspect snapshot, so a running system can be asked which anchor it
     * booted under -- not just read from a boot log that has scrolled
     * away. See g_trust_anchor_state in boot_init_trust_anchor() above. */
    inspect_view.anchor_tier = g_trust_anchor_state.tier;

#if defined(__aarch64__)
    /*
     * Reserve all guest RAM as 2 MiB frames before loading any PD ELF. Small
     * boot objects fragment untyped watermarks; allocating guest RAM inside
     * the late PD loop forced hundreds of thousands of 4 KiB retypes.
     */
    {
        seL4_Error reserve_err = reserve_guest_ram_frames(sys);
        dbg_puts("[rt] early guest RAM large-page reservation err=");
        dbg_hex((seL4_Word)reserve_err);
        dbg_puts("\n");
        if (reserve_err != seL4_NoError) return;
    }
#endif

    /* Allocate notifications before spawning: serial_virt needs send-only
     * capabilities to VMM notifications even when those VMMs spawn later. */
    uint32_t serial_virt_index = SYSTEM_MAX_PDS;
    uint32_t blk_virt_index = SYSTEM_MAX_PDS;
    uint32_t net_virt_index = SYSTEM_MAX_PDS;
    uint32_t native_net_index = SYSTEM_MAX_PDS;
    uint32_t log_drain_index = SYSTEM_MAX_PDS;
#ifdef AGENTOS_GUEST_INPUT
    uint32_t input_service=SYSTEM_MAX_PDS;
    uint32_t input_clients[INPUT_PEERS];
    for (uint32_t f=0;f<INPUT_PEERS;++f) input_clients[f]=SYSTEM_MAX_PDS;
#endif
#ifdef AGENTOS_FRAMEBUFFER_ENABLED
    uint32_t fb_service = SYSTEM_MAX_PDS;
    uint32_t fb_clients[FB_PEERS];
    for (uint32_t f = 0; f < FB_PEERS; ++f) fb_clients[f] = SYSTEM_MAX_PDS;
#endif
    for (uint32_t i = 0; i < sys->pd_count; i++) {
        const pd_desc_t *pd = &sys->pds[i];
        if (pd->self_svc_id == SVC_ID_SERIAL_VIRT) serial_virt_index = i;
        if (pd->self_svc_id == SVC_ID_BLK_VIRT) blk_virt_index = i;
        if (pd->self_svc_id == SVC_ID_NET_VIRT) net_virt_index = i;
#ifdef AGENTOS_NATIVE_RUST_TEST
        if (pd->self_svc_id == SVC_ID_NATIVE_RUST_PROBE) native_net_index = i;
#elif defined(AGENTOS_TILE_NET)
        if (name_eq(pd->name, "child_spawn_parent")) native_net_index = i;
#endif
        if (pd->self_svc_id == SVC_ID_LOG_DRAIN) log_drain_index = i;
#ifdef AGENTOS_GUEST_INPUT
        if (pd->self_svc_id == SVC_ID_INPUT_VIRT) input_service=i;
        if (pd_is_guest_vmm(pd)) input_clients[pd_is_secondary_guest_vmm(pd) ? 1u : 0u]=i;
        if (pd->self_svc_id == SVC_ID_CC_PD) input_clients[AOS_INPUT_CLIENTS]=i;
#endif
#ifdef AGENTOS_FRAMEBUFFER_ENABLED
        if (pd->self_svc_id == SVC_ID_FRAMEBUFFER_QUEUE) fb_service = i;
#ifdef AGENTOS_FRAMEBUFFER_TEST
        if (pd->self_svc_id == SVC_ID_FRAMEBUFFER_TEST0) fb_clients[0] = i;
        if (pd->self_svc_id == SVC_ID_FRAMEBUFFER_TEST1) fb_clients[1] = i;
#else
        if (pd_is_guest_vmm(pd)) fb_clients[pd_is_secondary_guest_vmm(pd) ? 1u : 0u] = i;
#endif
        if (pd->self_svc_id == SVC_ID_CC_PD) fb_clients[AOS_FB_OBSERVER_CLIENT] = i;
#endif
        if (pd->irq_count || pd_is_guest_vmm(pd) ||
#ifdef AGENTOS_X86_CC_PCI
            pd->self_svc_id == SVC_ID_CC_PD ||
#endif
            pd->self_svc_id == SVC_ID_OPERATOR_SESSION ||
            pd->self_svc_id == SVC_ID_LOG_DRAIN ||
            pd->self_svc_id == SVC_ID_NET_VIRT ||
            i == native_net_index ||
            pd->self_svc_id == SVC_ID_BLK_VIRT ||
            pd->self_svc_id == SVC_ID_SERIAL_VIRT) {
            seL4_Error err = ut_alloc(seL4_NotificationObject,
                seL4_NotificationBits, seL4_CapInitThreadCNode,
                PD_SLOT_NTFN(i), 64u);
            if (err != seL4_NoError) {
                dbg_puts("[rt] notification allocation failed; refusing partial boot\n");
                return;
            }
            g_pd_notifications[i] = (seL4_CPtr)PD_SLOT_NTFN(i);
        }
    }
#ifdef AGENTOS_GUEST_INPUT
    if (input_service==SYSTEM_MAX_PDS || input_clients[AOS_INPUT_CLIENTS]==SYSTEM_MAX_PDS ||
        (input_clients[0]==SYSTEM_MAX_PDS && input_clients[1]==SYSTEM_MAX_PDS)) return;
    for (uint32_t f=0;f<2;++f)
        if (ut_alloc_cap(seL4_NotificationObject,seL4_NotificationBits,
                         &g_input_notify[f])!=seL4_NoError) {
            dbg_puts("[rt] input notification allocation failed; refusing boot\n");
            return;
        }
    for (uint32_t f=0;f<INPUT_PEERS;++f)
        if (allocate_guest_queue_frame(AOS_GUEST_QUEUE_INPUT,f,&g_input_frames[f])!=seL4_NoError) {
            dbg_puts("[rt] input queue allocation failed; refusing boot\n");
            return;
        }
#endif
#ifdef AGENTOS_DISPLAY_RAMFB
    if (display_allocate()!=seL4_NoError) {
        dbg_puts("[rt] display allocation failed; refusing boot\n");
        return;
    }
#endif
#ifdef AGENTOS_FRAMEBUFFER_ENABLED
    if (fb_service == SYSTEM_MAX_PDS ||
        (fb_clients[0] == SYSTEM_MAX_PDS && fb_clients[1] == SYSTEM_MAX_PDS)) return;
    for (uint32_t f = 0; f <= FB_PEERS; ++f) {
        if (ut_alloc_cap(seL4_NotificationObject, seL4_NotificationBits,
                         &g_framebuffer_notify[f]) != seL4_NoError) {
            dbg_puts("[rt] framebuffer notification allocation failed; refusing boot\n");
            return;
        }
    }
    for (uint32_t f = 0; f < FB_ARENA_FRAMES; ++f) {
        if (allocate_guest_graphics_frame(f / AOS_GUEST_GRAPHICS_ARENA_FRAMES,
                         AOS_GUEST_GRAPHICS_ARENA_INDEX + f % AOS_GUEST_GRAPHICS_ARENA_FRAMES,
                         &g_framebuffer_arena[f]) != seL4_NoError) {
            dbg_puts("[rt] framebuffer arena allocation failed; refusing boot\n");
            return;
        }
    }
    for (uint32_t f = 0; f < FB_PEERS; ++f) {
        if (allocate_guest_graphics_frame(f, AOS_GUEST_GRAPHICS_QUEUE_INDEX,
                         &g_framebuffer_frames[f]) != seL4_NoError) {
            dbg_puts("[rt] framebuffer queue allocation failed; refusing boot\n");
            return;
        }
    }
#endif
    _Static_assert(AOS_SERIAL_FRAME_SIZE == (1UL << seL4_ARCH_LargePageBits),
                   "serial queue pages must match the architecture large-page object");
    _Static_assert(AOS_BLK_SHMEM_FRAME_SIZE == (1UL << seL4_ARCH_LargePageBits),
                   "block queue pages must match the architecture large-page object");
    _Static_assert(AOS_NET_SHMEM_FRAME_SIZE == (1UL << seL4_ARCH_LargePageBits),
                   "network queue pages must match the architecture large-page object");
    if (net_virt_index != SYSTEM_MAX_PDS) {
        for (uint32_t f = 0; f < AOS_NET_SHMEM_FRAMES; f++) {
            if (allocate_guest_queue_frame(AOS_GUEST_QUEUE_NET, f,
                             &g_net_shared_frame_caps[f]) != seL4_NoError) {
                dbg_puts("[rt] network queue allocation failed; refusing partial boot\n");
                return;
            }
        }
    }
    if (blk_virt_index != SYSTEM_MAX_PDS) {
        for (uint32_t f = 0; f < AOS_BLK_SHMEM_FRAMES; f++) {
            const uint32_t first = AOS_BLK_CLIENT_BASE / AOS_BLK_SHMEM_FRAME_SIZE;
            if (allocate_guest_queue_frame(AOS_GUEST_QUEUE_BLOCK,
                             f >= first ? f - first : 2u,
                             &g_blk_virt_frame_caps[f]) != seL4_NoError) {
                dbg_puts("[rt] block queue allocation failed; refusing partial boot\n");
                return;
            }
        }
    }
    if (serial_virt_index != SYSTEM_MAX_PDS) {
        for (uint32_t f = 0; f < AOS_SERIAL_FRAMES; f++) {
            if (allocate_guest_queue_frame(AOS_GUEST_QUEUE_SERIAL, f,
                             &g_serial_virt_frames[f]) != seL4_NoError) {
                dbg_puts("[rt] serial queue allocation failed; refusing partial boot\n");
                return;
            }
        }
    }

#ifdef AGENTOS_LOG_RINGS
    if (!allocate_serial_clients(sys)) {
        dbg_puts("[rt] serial client allocation failed; refusing startup\n");
        return;
    }
    if (log_drain_index == SYSTEM_MAX_PDS || sys->pd_count > AOS_LOG_CLIENTS) {
        dbg_puts("[rt] missing log drain or excessive clients; refusing boot\n");
        return;
    }
    g_log_config.magic = AOS_LOG_CONFIG_MAGIC;
    g_log_config.version = AOS_LOG_VERSION;
    g_log_config.count = sys->pd_count;
    for (uint32_t i = 0; i < sys->pd_count; i++) {
        const pd_desc_t *pd = &sys->pds[i];
        aos_log_identity_t *id = &g_log_config.clients[i];
        id->enabled = pd->self_svc_id != SVC_ID_LOG_DRAIN && pd->self_svc_id != SVC_ID_SERIAL;
        id->service_id = pd->self_svc_id;
        for (uint32_t n = 0; n + 1 < sizeof(id->name) && pd->name[n]; n++) id->name[n] = pd->name[n];
        if (!id->enabled) continue;
        if (ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &g_log_frames[i]) != seL4_NoError ||
            pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, g_log_frames[i], RT_VQ_SCRATCH_VA) != seL4_NoError) {
            dbg_puts("[rt] log ring allocation failed; refusing boot\n");
            return;
        }
        aos_log_ring_t *ring = (void *)RT_VQ_SCRATCH_VA;
        ring->magic = AOS_LOG_MAGIC;
        ring->lost_writes = 0;
        AGENTOS_MEMORY_FENCE();
        seL4_ARCH_Page_Unmap(g_log_frames[i]);
    }
#endif

    /* Print the trust anchor banner now that the UART/COM1 is live (see
     * boot_announce_trust_anchor()'s comment for why this is deferred from
     * Step 0 rather than printed right after boot_init_trust_anchor()). */
    boot_announce_trust_anchor();

    /* ── Step 3.5: Verify the signed boot manifest before spawning anything ──
     *
     * Every architecture this tree builds (AArch64, x86_64, RISC-V) embeds
     * a PD bundle, so AGENTOS_HAS_PD_BUNDLE is 1 everywhere today and the
     * refusal below is always compiled in. A bundle with no PDs in it
     * (bundle_size() == 0) is NOT "nothing to verify, skip ahead" — it is
     * a build/link defect and refuses boot with its own diagnostic, same
     * as every other manifest failure. This is an ASSERTION, not an
     * inference from whatever the build happened to produce: nothing can
     * reach the spawn loop with an empty bundle (the seL4 extra-BootInfo
     * PD-loading path has no producer anywhere in this tree, on any
     * architecture), but if that ever changes, this refuses boot instead
     * of silently falling through to unverified spawning.
     *
     * The #if is retained for a future architecture that genuinely loads
     * PDs some other way; it is a compile-time, per-architecture fact (see
     * AGENTOS_HAS_PD_BUNDLE above), never a runtime flag, env var, or
     * #ifdef an attacker or operator can flip.
     */
    int manifest_trusted = 0;
    if (bundle_size() > 0u) {
        manifest_trusted = boot_verify_manifest();
        if (!manifest_trusted) {
            dbg_puts("[rt] refusing boot: PD image manifest failed verification\n");
            return;
        }
#if AGENTOS_HAS_PD_BUNDLE
    } else {
        dbg_puts("[rt] PD bundle EMPTY on a bundle-capable target: refusing to start any PD\n");
        return;
#endif
    }

    /* ── Step 4: Load and start each PD ───────────────────────────────────── */
    dbg_puts("[rt] starting ");
    dbg_hex((seL4_Word)sys->pd_count);
    dbg_puts(" PDs\n");

#ifdef AGENTOS_RECEIVER_GROUPS
    const char *bindings[SYSTEM_MAX_PDS];
#ifdef AGENTOS_RECEIVER_NET_PERIOD_US
    bool net_binding[SYSTEM_MAX_PDS];
#if defined(AGENTOS_RECEIVER_BLOCK50) || defined(AGENTOS_RECEIVER_BLOCK2)
    bool block_binding[SYSTEM_MAX_PDS];
#ifdef AGENTOS_RECEIVER_BLOCK2
    enum { block_budget = 2000, block_period = 100000 };
#else
    enum { block_budget = 500, block_period = 50000 };
    _Static_assert(block_budget * 100u == block_period, "block share changed");
#endif
#endif
#ifdef AGENTOS_RECEIVER_GUEST10
    enum { net_period = AGENTOS_RECEIVER_NET_PERIOD_US, net_budget = 3u * net_period / 100u };
    _Static_assert(net_period == 10000u || net_period == 20000u, "invalid network period");
    _Static_assert(net_budget * 100u == 3u * net_period, "network share changed");
#else
    enum { net_budget = 200, net_period = 20000 };
    _Static_assert(net_budget * 100u == net_period, "network share changed");
#endif
#endif
#if defined(AGENTOS_SOURCE_BLOCK_TEST) && AGENTOS_SOURCE_BLOCK_TEST == 250
    enum { service_budget = 2500, service_period = 250000 };
#elif defined(AGENTOS_SOURCE_BLOCK_TEST) && AGENTOS_SOURCE_BLOCK_TEST == 50
    enum { service_budget = 500, service_period = 50000 };
#elif defined(AGENTOS_RECEIVER_IO10)
    enum { service_budget = 100, service_period = 10000 };
#else
    enum { service_budget = 1000, service_period = 100000 };
#endif
    _Static_assert(service_budget * 100u == service_period, "I/O share changed");
    unsigned bound = 0;
#endif
#ifdef AGENTOS_PC99_RECYCLE
    /* Re-enter only the signed client descriptor on subsequent launches. */
    for (; cycle.generation < PC99_GENERATIONS; ++cycle.generation) {
    if (cycle.generation) {
        --started;
        report = seL4_CapNull;
    }
    for (uint32_t i = cycle.generation ? PC99_CLIENT_INDEX : 0;
         i < (cycle.generation ? PC99_CLIENT_INDEX + 1 : sys->pd_count); i++) {
        if (i == PC99_CLIENT_INDEX && !pc99_begin(&cycle)) return;
        if (i == PC99_SURVIVOR_INDEX && (!report || started != i)) return;
#else
    for (uint32_t i = 0u; i < sys->pd_count; i++) {
#endif
#ifdef AGENTOS_PC99_ADMIT
        // A failed setup can continue the loop without starting a TCB.
        // Check the entire prefix before preparing either client.
        if (i >= PC99_CLIENT_INDEX) {
            if (!pc99_signature_verified || sys->pd_count != PC99_DOMAIN_COUNT || started != i) {
                dbg_puts("[rt] PC99 incomplete prefix\n");
                pc99_park();
            }
            if (i == PC99_CLIENT_INDEX) {
                if (!pc99_admit()) {
                    dbg_puts("[rt] PC99 admission refused\n");
                    pc99_park();
                }
                dbg_puts("[rt] PC99 admission granted\n");
            }
        }
#endif
        const pd_desc_t *pd = &sys->pds[i];
#ifdef AGENTOS_RECEIVER_GROUPS
        /* The UART belongs to serial_pd by now. Flush complete lines via
         * its existing IPC protocol before the receiver can report ready. */
        if (pd_is_guest_vmm(pd) && bound) {
            serial_log_t *log = root_diagnostic_log();
            if (!log) return;
            for (unsigned j = 0; j < bound; j++) {
#if defined(AGENTOS_SOURCE_BLOCK_TEST) && AGENTOS_SOURCE_BLOCK_TEST == 250
                const char *prefix = "[rt] source 2500/250000 ";
#elif defined(AGENTOS_SOURCE_BLOCK_TEST) && AGENTOS_SOURCE_BLOCK_TEST == 50
                const char *prefix = "[rt] source 500/50000 ";
#elif defined(AGENTOS_SOURCE_BLOCK_TEST)
                const char *prefix = "[rt] source 1000/100000 ";
#elif defined(AGENTOS_RECEIVER_IO10)
                const char *prefix = "[rt] receiver 100/10000 ";
#elif defined(AGENTOS_RECEIVER_NET_PERIOD_US)
#ifdef AGENTOS_RECEIVER_GUEST10
                const char *prefix = net_binding[j] ?
                                     (net_period == 10000u ? "[rt] receiver 300/10000 " :
                                                            "[rt] receiver 600/20000 ") :
#ifdef AGENTOS_RECEIVER_BLOCK2
                                     block_binding[j] ? "[rt] receiver 2000/100000 " :
#else
#ifdef AGENTOS_RECEIVER_BLOCK50
                                     block_binding[j] ? "[rt] receiver 500/50000 " :
#endif
#endif
#else
                const char *prefix = net_binding[j] ? "[rt] receiver 200/20000 " :
#endif
                                                     "[rt] receiver 1000/100000 ";
#else
                const char *prefix = "[rt] receiver 1000/100000 ";
#endif
                for (const char *s = prefix; *s; s++)
                    serial_log_putc(log, *s);
                for (const char *s = bindings[j]; *s; s++)
                    serial_log_putc(log, *s);
                serial_log_putc(log, '\n');
            }
            bound = 0;
        }
#endif

        /* ── 4a: Create VSpace ──────────────────────────────────────────── */
        /*
         * pd_vspace_create takes (pd_cnode, asid_pool).
         * At this point we don't yet have the PD's own CNode; pass the
         * ASID pool cap (seL4_CapInitThreadASIDPool) and the init CNode as
         * the PD CNode placeholder.  The real PD CNode is allocated in 4c
         * and subsequently assigned to the TCB.
         *
         * NOTE: pd_vspace_create internally uses ut_alloc to retype
         * paging structures.  The returned vspace_cap is stored in the
         * root task's CNode at PD_SLOT_VSPACE(i).
         */
        dbg_puts("[rt] pd[");
        dbg_hex((seL4_Word)i);
        dbg_puts("] ");
        dbg_puts(pd->name);
        dbg_puts(": vspace...\n");

        pd_vspace_result_t vr_create =
            pd_vspace_create(seL4_CapInitThreadCNode,
                             seL4_CapInitThreadASIDPool);
#ifdef AGENTOS_PC99_ADMIT_SKIP
        if (i == PC99_CLIENT_INDEX) vr_create.error = seL4_NotEnoughMemory;
#endif
        if (vr_create.error != 0) {
            dbg_puts("[rt] pd vspace_create fail err=");
            dbg_hex((seL4_Word)vr_create.error);
            dbg_puts("\n");
            continue;
        }
        seL4_CPtr vspace = vr_create.vspace_cap;
#if defined(__aarch64__)
        seL4_CPtr guest_vspace = seL4_CapNull;
        seL4_CPtr guest_paging_pool = seL4_CapNull;
        seL4_CPtr guest_asid_pool = seL4_CapNull;
        if (pd_is_guest_vmm(pd)) {
            _Static_assert(AOS_GUEST_PAGING_POOL_CAP > AOS_GUEST_IPC_FRAME_CAP &&
                AOS_GUEST_ASID_POOL_CAP < AOS_GUEST_RAM_POOL_BASE,
                "paging grants must not overlap execution or RAM slots");
            if (ut_alloc_cap(seL4_UntypedObject, AOS_GUEST_PAGING_POOL_BITS,
                    &guest_paging_pool) != seL4_NoError ||
                create_guest_asid_pool(&guest_asid_pool) != seL4_NoError) {
                dbg_puts("[rt] private guest paging allocation failed; stopping boot\n");
                return;
            }
            pd_vspace_result_t guest_vr =
                pd_vspace_create_private(guest_asid_pool, guest_paging_pool);
            if (guest_vr.error != 0) {
                dbg_puts("[rt] guest vspace_create fail err=");
                dbg_hex((seL4_Word)guest_vr.error);
                dbg_puts("\n");
                return;
            }
            guest_vspace = guest_vr.vspace_cap;
        }
#endif

        /* ── 4b: Allocate IPC buffer frame ──────────────────────────────── */
        seL4_Error err = ut_alloc(seL4_ARM_SmallPageObject,
                                   0u /* size_bits: fixed 4 KB page */,
                                   seL4_CapInitThreadCNode,
                                   PD_SLOT_IPC_FRAME(i),
                                   64u /* dest_depth */);
        if (err != seL4_NoError) {
            dbg_puts("[rt] pd ipc_frame alloc fail err=");
            dbg_hex((seL4_Word)err);
            dbg_puts("\n");
            continue;
        }
        seL4_CPtr ipc_frame = PD_SLOT_IPC_FRAME(i);

        /* ── 4c: Allocate CNode for the PD ─────────────────────────────── */
        err = ut_alloc(seL4_CapTableObject,
                        pd->cnode_size_bits,
                        seL4_CapInitThreadCNode,
                        PD_SLOT_CNODE(i),
                        64u);
        if (err != seL4_NoError) {
            dbg_puts("[rt] pd cnode alloc fail err=");
            dbg_hex((seL4_Word)err);
            dbg_puts("\n");
            continue;
        }
        seL4_CPtr pd_cnode = PD_SLOT_CNODE(i);

        /* ── 4d: Locate embedded ELF ────────────────────────────────────── */
        const void *elf_data = boot_find_elf(bi, pd->elf_path);
        seL4_Word   elf_size = boot_elf_size(bi, pd->elf_path);

        dbg_puts("[rt] pd elf ");
        dbg_puts(pd->elf_path);
        dbg_puts(elf_data ? " found" : " NOT FOUND\n");
        if (elf_data) {
            const uint64_t *ewords = (const uint64_t *)elf_data;
            dbg_puts(" @");
            dbg_hex((seL4_Word)elf_data);
            dbg_puts(" sz=");
            dbg_hex(elf_size);
            dbg_puts(" hdr=");
            dbg_hex((seL4_Word)ewords[0]); /* first 8 bytes (ELF magic + class etc) */
            dbg_puts(" e_entry=");
            /* ELF64 e_entry is at offset 24 (bytes 24-31) */
            dbg_hex(((const uint64_t *)elf_data)[3]);
            dbg_puts("\n");
        }

        /* ── 4d.5: Verify this PD's ELF digest against the signed manifest ──
         *
         * elf_data/elf_size here are exactly [elf_off, elf_off+elf_len) as
         * boot_find_elf()/boot_elf_size() resolved them from the embedded
         * bundle above — the identical bytes pd_vspace_load_elf() is about
         * to read in 4e. Hashing anything else would check the wrong
         * bytes.
         *
         * T10: this check ALWAYS runs when the manifest structurally
         * parsed (manifest_trusted means "structurally valid", not "this
         * tier trusts it" — see boot_verify_manifest()'s comment). What
         * happens on failure is the trust anchor's gating policy, decided
         * here via aos_anchor_gates_boot(), not by skipping the check:
         *   - gating tiers (VENDOR/MOK): refuses the ENTIRE boot (not just
         *     this PD) and names the image, identical to T3's original
         *     unconditional behavior;
         *   - AOS_ANCHOR_NONE: reports the SAME failure just as loudly,
         *     then falls through to 4e and loads the ELF anyway — the
         *     tampering is visible in the log, and THIS PD's boot
         *     proceeds regardless of the mismatch. PDs already started
         *     earlier in this loop are unaffected either way. (This is
         *     scoped to a digest MISMATCH specifically: a structurally
         *     absent or invalid manifest is refused earlier, at Step 3.5,
         *     on every tier — this loop never runs without one.)
         */
        if (manifest_trusted) {
            int in_bundle = boot_elf_in_verified_bundle(elf_data, elf_size);
            int digest_rc = in_bundle ? boot_verify_pd_digest(pd->name, elf_data, elf_size)
                                       : PD_DIGEST_NO_BYTES;

            if (!in_bundle || digest_rc != PD_DIGEST_OK) {
                dbg_puts("[rt] pd ");
                dbg_puts(pd->name);
                if (!in_bundle) {
                    dbg_puts(": ELF not sourced from the verified bundle");
                } else {
                    switch (digest_rc) {
                    case PD_DIGEST_NO_BYTES:
                        dbg_puts(": no ELF bytes to verify");
                        break;
                    case PD_DIGEST_NO_ENTRY:
                        dbg_puts(": no boot manifest entry");
                        break;
                    case PD_DIGEST_MISMATCH:
                    default:
                        dbg_puts(": ELF digest MISMATCH against signed manifest");
                        break;
                    }
                }

                if (aos_anchor_gates_boot(&g_trust_anchor_state)) {
                    dbg_puts("; refusing boot\n");
                    return;
                }
                dbg_puts("; CONTINUING -- ");
                dbg_puts(aos_anchor_tier_name(g_trust_anchor_state.tier));
                dbg_puts(" trust anchor does not gate boot\n");
            }
        }

        /* ── 4e: Load ELF into VSpace ───────────────────────────────────── */
        pd_vspace_result_t vr = pd_vspace_load_elf(vspace,
                                                    elf_data,
                                                    (uint32_t)elf_size,
                                                    pd->stack_size);
        if (vr.error != 0) {
            dbg_puts("[rt] pd load_elf fail err=");
            dbg_hex((seL4_Word)vr.error);
            dbg_puts("\n");
            continue;
        }

        /* ── 4f: Create and configure TCB ───────────────────────────────── */
        /*
         * Use the IPC buffer frame cap allocated in 4b, and the IPC buffer
         * virtual address from pd_vspace_load_elf (stored in vr.ipc_buf_va).
         * If the VSpace loader did not map an IPC buffer, fall back to the
         * well-known PD_IPC_BUF_VA constant.
         */
        seL4_Word ipc_buf_va = (vr.ipc_buf_va != 0u) ? vr.ipc_buf_va : (seL4_Word)PD_IPC_BUF_VA;
        seL4_CPtr ipc_buf_cap = (vr.ipc_buf_cap != seL4_CapNull) ? vr.ipc_buf_cap : ipc_frame;

        dbg_puts("[rt] pd_cnode=");
        dbg_hex((seL4_Word)pd_cnode);
        dbg_puts(" vspace=");
        dbg_hex((seL4_Word)vspace);
        dbg_puts(" ipc_va=");
        dbg_hex(ipc_buf_va);
        dbg_puts(" ipc_cap=");
        dbg_hex((seL4_Word)ipc_buf_cap);
        dbg_puts("\n");

        pd_tcb_result_t tr = pd_tcb_create(seL4_CapInitThreadCNode,
                                            PD_SLOT_TCB(i),
                                            vspace,
                                            pd_cnode,
                                            ipc_buf_cap,
                                            ipc_buf_va,
                                            pd->priority,
                                            pd->cnode_size_bits);
        if (tr.error != 0) {
            dbg_puts("[rt] pd tcb_create fail err=");
            dbg_hex((seL4_Word)tr.error);
            dbg_puts("\n");
            continue;
        }
        dbg_puts("[rt] pd TCB ok tcb=");
        dbg_hex((seL4_Word)tr.tcb_cap);
        dbg_puts("\n");

        /* seL4_TCB_SetSpace removed: Configure already set cspace/vspace above.
         * fault_ep is set via seL4_TCB_SetSchedParams in the MCS block below. */

        /* ── 4f.5: Allocate and bind scheduling context (seL4 MCS) ──────── */
        /*
         * seL4 MCS requires every active thread to have a Scheduling Context (SC)
         * object bound to its TCB before seL4_TCB_Resume will make the thread
         * runnable.  Without an SC the thread is "passive" — it can only run
         * when invoked via a protected procedure call that donates the caller's SC.
         *
         * For active PDs we allocate a fresh SC and bind it to the TCB.
         * Normal IPC servers receive a conservative budget. VMM PDs receive
         * a larger budget because guest boot is CPU-bound between VM exits.
         * seL4_Time values are in MICROSECONDS.
         * The SchedControl capability is from bi->schedcontrol.start (CPU 0).
         */
#ifdef CONFIG_KERNEL_MCS
        {
            const bool frame_service=pd->self_svc_id==SVC_ID_FRAMEBUFFER_QUEUE ||
                                     pd->self_svc_id==SVC_ID_DISPLAY_RAMFB;
            const bool cc_service=pd->self_svc_id==SVC_ID_CC_PD;
            const bool execution_runner=pd->self_svc_id==SVC_ID_X86_RUNNER ||
                                        pd->self_svc_id==SVC_ID_X86_AP_RUNNER ||
                                        pd->self_svc_id==SVC_ID_X86_SECONDARY_RUNNER ||
                                        pd->self_svc_id==SVC_ID_X86_SECONDARY_AP_RUNNER;
#ifdef AGENTOS_TRACE_BATCH
            /* Separate 4% scheduling profile for the trace batch experiment. */
            const bool pressure_service = name_eq(pd->name, "child_spawn_parent") ||
                pd->self_svc_id == SVC_ID_SERIAL || pd->self_svc_id == SVC_ID_LOG_DRAIN;
#endif
#ifdef AGENTOS_RECEIVER_GROUPS
            /* Private QEMU receiver and v7 source block trials only. */
            _Static_assert(PD_DEFAULT_SC_BUDGET_US == 10000u &&
                           PD_DEFAULT_SC_PERIOD_US == 1000000u &&
                           seL4_MinSchedContextBits == 7u, "receiver baseline changed");
            unsigned group = 0u;
            switch (pd->self_svc_id) {
            case SVC_ID_NET_PD: case SVC_ID_NET_VIRT: group = 1u; break;
            case SVC_ID_SERIAL: case SVC_ID_SERIAL_VIRT: group = 2u; break;
            case SVC_ID_VIRTIO_BLK: case SVC_ID_BLK_VIRT:
            case SVC_ID_BLOCK_SERVICE: group = 4u; break;
            case SVC_ID_LOG_DRAIN: group = 8u; break;
            default: break;
            }
            const bool short_period = (group & AGENTOS_RECEIVER_GROUPS) != 0u;
#ifdef AGENTOS_RECEIVER_NET_PERIOD_US
#if defined(AGENTOS_RECEIVER_BLOCK50) || defined(AGENTOS_RECEIVER_BLOCK2)
            const seL4_Word selected_budget = group == 4u ? block_budget :
                                              group == 1u ? net_budget : service_budget;
            const seL4_Word selected_period = group == 4u ? block_period :
                                              group == 1u ? net_period : service_period;
#else
            const seL4_Word selected_budget = group == 1u ? net_budget : service_budget;
            const seL4_Word selected_period = group == 1u ? net_period : service_period;
#endif
#else
            const seL4_Word selected_budget = service_budget;
            const seL4_Word selected_period = service_period;
#endif
#endif
#ifdef AGENTOS_RECEIVER_SHORT_VMM
            /* Shorten only the primary monitor's refill interval. Guest
             * execution retains its own longer, independent reservation. */
            _Static_assert(AGENTOS_RECEIVER_GROUPS == 7 && VMM_SC_BUDGET_US == 25000u &&
                           VMM_SC_PERIOD_US == 100000u, "invalid receiver VMM profile");
            const bool short_monitor = pd_is_guest_vmm(pd) && !pd_is_secondary_guest_vmm(pd);
#endif
            const bool frequent_refills=frame_service || cc_service || execution_runner
#ifdef AGENTOS_RECEIVER_GROUPS
                || short_period
#endif
#if defined(AGENTOS_RECEIVER_SHORT_VCPU) && defined(AGENTOS_RECEIVER_REFILLS)
                || (pd_is_guest_vmm(pd) && !pd_is_secondary_guest_vmm(pd))
#endif
#ifdef AGENTOS_RECEIVER_SHORT_VMM
                || short_monitor
#endif
#ifdef AGENTOS_TRACE_BATCH
                || pressure_service
#endif
#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
                || pd_is_guest_vmm(pd)
#endif
                ;
            const seL4_Word sc_bits=seL4_MinSchedContextBits+(frequent_refills ? 3u : 0u);
            seL4_Error sc_err = ut_alloc(seL4_SchedContextObject,
                                          sc_bits,
                                          seL4_CapInitThreadCNode,
                                          PD_SLOT_SC(i),
                                          64u);
            if (sc_err != seL4_NoError) {
                dbg_puts("[rt] pd sc alloc fail err=");
                dbg_hex((seL4_Word)sc_err);
                dbg_puts("\n");
                continue;
            }

            seL4_Word sc_budget = PD_DEFAULT_SC_BUDGET_US;
            seL4_Word sc_period = PD_DEFAULT_SC_PERIOD_US;
#if defined(__aarch64__) && !defined(AGENTOS_RECEIVER_GROUPS)
            if (pd->self_svc_id == SVC_ID_SERIAL) {
                sc_budget = PL011_SC_BUDGET_US;
                sc_period = PL011_SC_PERIOD_US;
            }
#endif
#ifdef AGENTOS_CHILD_SHORT
            /* Pressure image only. Keep both shares, SC sizes and refill slots. */
            _Static_assert(2u * AOS_CHILD_SHORT_BUDGET_US == PD_DEFAULT_SC_BUDGET_US &&
                           2u * AOS_CHILD_SHORT_PERIOD_US == PD_DEFAULT_SC_PERIOD_US,
                           "short serial profile must halve budget and period");
            if (name_eq(pd->name, "child_spawn_parent") || pd->self_svc_id == SVC_ID_SERIAL) {
                sc_budget = AOS_CHILD_SHORT_BUDGET_US;
                sc_period = AOS_CHILD_SHORT_PERIOD_US;
            }
#elif defined(AGENTOS_CHILD_SPAWN_TEST) && !defined(AGENTOS_TRACE_BATCH)
            _Static_assert(4u * AOS_CHILD_PARENT_BUDGET_US == PD_DEFAULT_SC_BUDGET_US &&
                           4u * AOS_CHILD_PARENT_PERIOD_US == PD_DEFAULT_SC_PERIOD_US,
                           "ordinary parent must preserve its CPU share");
            if (name_eq(pd->name, "child_spawn_parent")) {
                sc_budget = AOS_CHILD_PARENT_BUDGET_US;
                sc_period = AOS_CHILD_PARENT_PERIOD_US;
            }
#endif
#ifdef AGENTOS_PC99_SURVIVE
            if (i == PC99_CLIENT_INDEX) {
                sc_budget = PC99_BUDGET_US;
                sc_period = PC99_PERIOD_US;
            }
#endif
#ifdef AGENTOS_RECEIVER_GROUPS
            if (short_period) {
                sc_budget = selected_budget;
                sc_period = selected_period;
            }
#endif
#ifdef AGENTOS_TRACE_BATCH
            if (pressure_service) {
                sc_budget = AOS_CHILD_SERVICE_BUDGET_US;
                sc_period = AOS_CHILD_SERVICE_PERIOD_US;
            }
#endif
            if (pd_is_guest_vmm(pd) || execution_runner) {
                sc_budget = VMM_SC_BUDGET_US;
                sc_period = VMM_SC_PERIOD_US;
#if defined(AGENTOS_CM5_WORKER_SPLIT) || defined(AGENTOS_SOURCE_SPLIT35)
                if (pd_is_guest_vmm(pd) && !pd_is_secondary_guest_vmm(pd))
                    sc_budget = AOS_PRIMARY_MONITOR_BUDGET_US;
#endif
#ifdef AGENTOS_RECEIVER_SHORT_VMM
                if (short_monitor) {
                    sc_budget = AOS_PRIMARY_MONITOR_BUDGET_US;
                    sc_period /= 10u;
                }
#endif
            } else if (frame_service) {
                sc_budget = FRAMEBUFFER_SC_BUDGET_US;
                sc_period = FRAMEBUFFER_SC_PERIOD_US;
            } else if (cc_service) {
                sc_budget = CC_SC_BUDGET_US;
                sc_period = CC_SC_PERIOD_US;
            }
#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
            /* Yield consumes the remaining polling budget. Serial retains
             * its qualified cadence; per-frame NIC IPC needs shorter gaps. */
            if (pd->self_svc_id == SVC_ID_SERIAL) {
                sc_budget = 1000u;
                sc_period = 10000u;
            } else if (pd->self_svc_id == SVC_ID_NET_PD) {
                sc_budget = X86_NET_SC_BUDGET_US;
                sc_period = X86_NET_SC_PERIOD_US;
            }
#endif

            const seL4_Word extra_refills = frequent_refills ? seL4_MaxExtraRefills(sc_bits) : 0u;
            const seL4_Word sc_flags = 0u;
            sc_err = seL4_SchedControl_ConfigureFlags(
                         schedcontrol_for_node(bi, sched_node_for_pd(pd)),
                         (seL4_SchedContext)PD_SLOT_SC(i),
                         sc_budget,
                         sc_period,
                         extra_refills,
                         0u,           /* badge */
                         sc_flags);
            if (sc_err != seL4_NoError) {
                dbg_puts("[rt] pd sc configure fail err=");
                dbg_hex((seL4_Word)sc_err);
                dbg_puts("\n");
                continue;
            }
#ifdef AGENTOS_CHILD_SHORT
            if (sc_budget == AOS_CHILD_SHORT_BUDGET_US &&
                sc_period == AOS_CHILD_SHORT_PERIOD_US && !frequent_refills) {
                if (pd->self_svc_id == SVC_ID_SERIAL) ++short_serial_count;
                if (name_eq(pd->name, "child_spawn_parent")) ++short_parent_count;
            }
#endif

            /*
             * seL4_TCB_SetSchedParams (MCS) — binds the SC, sets priority,
             * MCP, and fault endpoint all in one kernel invocation.
             * This replaces both seL4_SchedContext_Bind and the separate
             * seL4_TCB_SetSpace call that was used to install the fault_ep.
             * caps = [authority, sched_context, fault_ep]
             * MRs  = [mcp, priority]
             */
            seL4_CPtr pd_fault_ep = g_fault_ep;
#ifdef AGENTOS_PC99_REVOKE
            /* This derivative lives only in root and the client's TCB. */
            if (i == PC99_CLIENT_INDEX) {
                pd_fault_ep = ut_alloc_slot();
                if (!pd_fault_ep || seL4_CNode_Mint(seL4_CapInitThreadCNode, pd_fault_ep,
                        64u, seL4_CapInitThreadCNode, g_fault_ep, 64u, seL4_AllRights,
                        PC99_FAULT_BADGE) != seL4_NoError) return;
#ifdef AGENTOS_PC99_RECYCLE
                cycle.fault = pd_fault_ep;
#endif
            }
#endif
#ifdef ROOT_FAULT_PROBE
            if ((ROOT_PROBE_NATIVE == 4 && pd->self_svc_id == SVC_ID_FRAMEBUFFER_TEST0 + ROOT_PROBE_CLIENT) ||
                (ROOT_PROBE_NATIVE == 3 && pd->self_svc_id == SVC_ID_OPERATOR_SESSION) ||
                (ROOT_PROBE_NATIVE == 2 && pd->self_svc_id == SVC_ID_CC_PD) ||
                (ROOT_PROBE_NATIVE == 1 && i == native_net_index) ||
                (ROOT_PROBE_NATIVE == 5 && pd->self_svc_id == SVC_ID_CAP_LEND_BORROWER) ||
                (ROOT_PROBE_NATIVE == 6 && pd->self_svc_id == SVC_ID_LOG_DRAIN) ||
                (ROOT_PROBE_NATIVE == 0 && pd_is_guest_vmm(pd) &&
                 (uint32_t)pd_is_secondary_guest_vmm(pd) == ROOT_PROBE_CLIENT)) {
                pd_fault_ep = ut_alloc_slot();
                if (pd_fault_ep == seL4_CapNull ||
                    seL4_CNode_Mint(seL4_CapInitThreadCNode, pd_fault_ep, 64u,
                                   seL4_CapInitThreadCNode, g_fault_ep, 64u,
                                   seL4_AllRights, ROOT_PROBE_BADGE) != seL4_NoError) {
                    dbg_puts("[rt] block isolation probe endpoint failed\n");
                    continue;
                }
            }
#endif
            sc_err = seL4_TCB_SetSchedParams(
                         tr.tcb_cap,
                         seL4_CapInitThreadTCB, /* authority: root TCB, MCP=255 */
                         255u,                  /* mcp */
                         (seL4_Word)pd->priority,
                         (seL4_CPtr)PD_SLOT_SC(i),
                         pd_fault_ep);
            if (sc_err != seL4_NoError) {
                dbg_puts("[rt] pd SetSchedParams fail err=");
                dbg_hex((seL4_Word)sc_err);
                dbg_puts("\n");
                continue;
            }
#if defined(AGENTOS_CM5_WORKER_SPLIT) || defined(AGENTOS_SOURCE_SPLIT35)
            if (pd_is_guest_vmm(pd) && !pd_is_secondary_guest_vmm(pd)) {
                _Static_assert(AOS_PRIMARY_MONITOR_BUDGET_US + AOS_GUEST_CLIENT_BUDGET_US(0) ==
                               VMM_SC_PERIOD_US / 2u && AOS_GUEST_CLIENT_PERIOD_US(0) ==
                               VMM_SC_PERIOD_US, "worker reservation changed");
                serial_log_t *log = root_diagnostic_log();
                if (!log || sc_budget != 15000u || sc_period != 100000u) return;
#ifdef AGENTOS_SOURCE_SPLIT35
                serial_log_puts(log, "[rt] export monitor 15000/100000\n");
#else
                serial_log_puts(log, "[rt] CM5 monitor 15000/100000\n");
#endif
            }
#endif
#ifdef AGENTOS_TRACE_BATCH
            /* Check the arguments used for the successful configuration.
             * The object size alone only bounds the number of refills. */
            if (frequent_refills && sc_bits == seL4_MinSchedContextBits + 3u &&
                extra_refills == 56u && sc_flags == 0u &&
                sc_budget == 2000u && sc_period == 50000u) {
                if (pd->priority == 150u && name_eq(pd->name, "child_spawn_parent")) ++bound_parent;
                else if (pd->priority == 225u && pd->self_svc_id == SVC_ID_SERIAL) ++bound_serial;
                else if (pd->priority == 235u && pd->self_svc_id == SVC_ID_LOG_DRAIN) ++bound_collector;
            }
#elif defined(AGENTOS_CHILD_SPAWN_TEST) && !defined(AGENTOS_CHILD_SHORT)
            if (!frequent_refills && pd->priority == 225u && pd->self_svc_id == SVC_ID_SERIAL &&
                sc_budget == 5000u && sc_period == 500000u) ++normal_serial_count;
            if (!frequent_refills && pd->priority == 150u && name_eq(pd->name, "child_spawn_parent") &&
                sc_budget == 2500u && sc_period == 250000u) ++normal_parent_count;
#endif
#ifdef AGENTOS_RECEIVER_GROUPS
#ifdef AGENTOS_RECEIVER_SHORT_VMM
            if (short_monitor) {
                serial_log_t *log = root_diagnostic_log();
                if (!log || sc_budget != AOS_PRIMARY_MONITOR_BUDGET_US || sc_period != 10000u || !frequent_refills) return;
#ifdef AGENTOS_RECEIVER_GUEST40
                _Static_assert(AOS_PRIMARY_MONITOR_BUDGET_US == 1000u &&
#ifdef AGENTOS_RECEIVER_GUEST56
                               AOS_GUEST_CLIENT_PERIOD_US(1) == 100000u &&
#ifdef AGENTOS_RECEIVER_BLOCK2
                               AOS_GUEST_CLIENT_BUDGET_US(1) == 2000u && block_period == 100000u &&
                               AOS_GUEST_CLIENT_BUDGET_US(0) * 10u + AOS_GUEST_CLIENT_BUDGET_US(1) +
                               net_budget * 2u * (100000u / net_period) + block_budget * 3u == 70000u,
                               "receiver guest, network and block shares changed");
#else
                               AOS_GUEST_CLIENT_BUDGET_US(1) == 5000u &&
                               AOS_GUEST_CLIENT_BUDGET_US(0) * 10u + AOS_GUEST_CLIENT_BUDGET_US(1) +
                               net_budget * 2u * (100000u / net_period) == 67000u, "receiver CPU contract changed");
#endif
#else
#ifdef AGENTOS_RECEIVER_GUEST10
                               AOS_GUEST_CLIENT_BUDGET_US(0) * 2u + net_budget * 2u * (20000u / net_period) == 8400u &&
#else
                               AOS_GUEST_CLIENT_BUDGET_US(0) * 5u == AOS_GUEST_CLIENT_PERIOD_US(0) * 2u &&
#endif
                               AOS_GUEST_CLIENT_PERIOD_US(1) == 100000u &&
                               AOS_GUEST_CLIENT_BUDGET_US(1) == 25000u, "pair CPU contract changed");
#endif
                serial_log_puts(log, "[rt] receiver primary VMM only 1000/10000\n");
#else
                serial_log_puts(log, "[rt] receiver primary VMM only 2500/10000\n");
#endif
            }
#endif
            if (short_period && sc_budget == selected_budget && sc_period == selected_period) {
#ifdef AGENTOS_RECEIVER_NET_PERIOD_US
                net_binding[bound] = group == 1u;
#if defined(AGENTOS_RECEIVER_BLOCK50) || defined(AGENTOS_RECEIVER_BLOCK2)
                block_binding[bound] = group == 4u;
#endif
#endif
                bindings[bound++] = pd->name;
            }
#endif
            dbg_puts("[rt] pd SetSchedParams ok\n");
        }
#endif /* CONFIG_KERNEL_MCS */

        dbg_puts("[rt] pd SC bound, starting\n");

#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
        if (pd->self_svc_id == SVC_ID_SERIAL &&
            seL4_X86_IOPortControl_Issue(seL4_CapIOPortControl,
                AOS_SERIAL_UART_PORT,AOS_SERIAL_UART_PORT+7u,pd_cnode,
                AOS_SERIAL_UART_CAP_SLOT,pd->cnode_size_bits) != seL4_NoError) {
            dbg_puts("[rt] serial UART port grant failed; refusing PD start\n");
            continue;
        }
#endif
        seL4_CPtr pd_ntfn_cap = g_pd_notifications[i];
#ifdef AGENTOS_FRAMEBUFFER_ENABLED
        if (i == fb_service) pd_ntfn_cap = g_framebuffer_notify[FB_PEERS];
#endif
#ifdef AGENTOS_GUEST_INPUT
        if (i == input_service) pd_ntfn_cap = g_input_notify[0];
#endif
        if (pd->self_svc_id == SVC_ID_CC_PD && pd->irq_count > 0u) {
            if (pd_ntfn_cap == seL4_CapNull ||
                seL4_CNode_Copy(pd_cnode, PD_CNODE_SLOT_CC_IRQ_WAIT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, pd_ntfn_cap,
                    64u, seL4_CapRights_new(0, 0, 1, 0)) != seL4_NoError) {
                dbg_puts("[rt] CC IRQ wait grant failed; refusing PD start\n");
                continue;
            }
        }
        if (pd_ntfn_cap != seL4_CapNull) {
            seL4_Error ntfn_err = seL4_TCB_BindNotification(tr.tcb_cap, pd_ntfn_cap);
            if (ntfn_err != seL4_NoError) {
                dbg_puts("[rt] notification bind failed; refusing PD start\n");
                continue;
            }
        }

#ifdef AGENTOS_GUEST_INPUT
        uint32_t input_own=INPUT_PEERS+1u;
        if (i==input_service) input_own=INPUT_PEERS;
        for (uint32_t f=0;f<INPUT_PEERS;++f)
            if (i==input_clients[f]) input_own=f;
        if (input_own<=INPUT_PEERS) {
            seL4_Error err=seL4_NoError;
            if (input_own<AOS_INPUT_CLIENTS) {
                seL4_CPtr input_ep=ep_alloc_for_service(SVC_ID_INPUT_VIRT);
                if (input_ep==seL4_CapNull ||
                    seL4_CNode_Mint(pd_cnode,PD_CNODE_SLOT_INPUT_VIRT_EP,
                        pd->cnode_size_bits,seL4_CapInitThreadCNode,input_ep,64u,
                        seL4_CapRights_new(1,1,0,1),virt_client_badge(input_own))!=seL4_NoError) {
                    dbg_puts("[rt] input rebind endpoint grant failed; refusing boot\n");
                    return;
                }
            }
            if (input_own>=AOS_INPUT_CLIENTS)
                err=seL4_CNode_Copy(pd_cnode,PD_CNODE_SLOT_INPUT_WAIT,pd->cnode_size_bits,
                    seL4_CapInitThreadCNode,g_input_notify[input_own==INPUT_PEERS ? 0 : 1],
                    64u,seL4_CapRights_new(0,0,1,0));
            for (uint32_t f=0;f<INPUT_PEERS && err==seL4_NoError;++f) {
                if (i!=input_service && i!=input_clients[f]) continue;
                seL4_CPtr notify=g_input_notify[0];
                seL4_Word badge=(seL4_Word)1u<<f;
                seL4_Word slot=PD_CNODE_SLOT_INPUT_PEER_NOTIFY;
                if (i==input_service) {
                    slot+=f;
                    notify=f==AOS_INPUT_CLIENTS ? g_input_notify[1] :
                        (input_clients[f]==SYSTEM_MAX_PDS ? seL4_CapNull : g_pd_notifications[input_clients[f]]);
                    badge=f==AOS_INPUT_CLIENTS ? 1u : AOS_INPUT_VMM_WAKE_BADGE;
                }
                if (notify!=seL4_CapNull)
                    err=seL4_CNode_Mint(pd_cnode,slot,pd->cnode_size_bits,
                        seL4_CapInitThreadCNode,notify,64u,seL4_CapRights_new(0,0,0,1),badge);
                if (err!=seL4_NoError) break;
                seL4_Word copy=ut_alloc_slot();
                if (copy==seL4_CapNull) { err=seL4_NotEnoughMemory; break; }
                err=seL4_CNode_Copy(seL4_CapInitThreadCNode,copy,64u,
                    seL4_CapInitThreadCNode,g_input_frames[f],64u,seL4_AllRights);
                if (err==seL4_NoError)
                    err=pd_vspace_map_device_frame(vspace,copy,AOS_INPUT_SHMEM_VA+f*AOS_INPUT_FRAME_SIZE);
            }
            if (err!=seL4_NoError) {
                dbg_puts("[rt] input queue/capability grant failed; refusing PD start\n");
                continue;
            }
        }
#endif
#ifdef AGENTOS_DISPLAY_RAMFB
        if ((pd->self_svc_id==SVC_ID_DISPLAY_RAMFB || pd->self_svc_id==SVC_ID_FRAMEBUFFER_QUEUE) &&
            display_grant(pd,pd_cnode,vspace)!=seL4_NoError) {
            dbg_puts("[rt] display mapping failed; refusing boot\n");
            return;
        }
#endif
#ifdef AGENTOS_FRAMEBUFFER_ENABLED
        uint32_t fb_own = FB_PEERS + 1u;
        if (i == fb_service) fb_own = FB_PEERS;
        for (uint32_t f = 0; f < FB_PEERS; ++f)
            if (i == fb_clients[f]) fb_own = f;
        if (fb_own <= FB_PEERS) {
#ifdef AGENTOS_GUEST_GRAPHICS
            if (fb_own<AOS_FB_CLIENTS) {
                seL4_CPtr fb_ep=ep_alloc_for_service(SVC_ID_FRAMEBUFFER_QUEUE);
                if (fb_ep==seL4_CapNull ||
                    seL4_CNode_Mint(pd_cnode,PD_CNODE_SLOT_FB_REBIND_EP,
                        pd->cnode_size_bits,seL4_CapInitThreadCNode,fb_ep,64u,
                        seL4_CapRights_new(1,1,0,1),virt_client_badge(fb_own))!=seL4_NoError) {
                    dbg_puts("[rt] graphics rebind endpoint grant failed; refusing boot\n");
                    return;
                }
            }
#endif
            seL4_Error err = seL4_CNode_Copy(pd_cnode, PD_CNODE_SLOT_FB_WAIT,
                pd->cnode_size_bits, seL4_CapInitThreadCNode, g_framebuffer_notify[fb_own],
                64u, seL4_CapRights_new(0, 0, 1, 0));
            for (uint32_t f = 0; f < FB_PEERS && err == seL4_NoError; ++f) {
                if (i != fb_service && i != fb_clients[f]) continue;
                uint32_t peer = i == fb_service ? f : FB_PEERS;
                seL4_Word slot = PD_CNODE_SLOT_FB_PEER_NOTIFY + (i == fb_service ? f : 0);
                if (i != fb_service || fb_clients[f] != SYSTEM_MAX_PDS)
                    err = seL4_CNode_Mint(pd_cnode, slot, pd->cnode_size_bits,
                        seL4_CapInitThreadCNode, g_framebuffer_notify[peer], 64u,
                        seL4_CapRights_new(0, 0, 0, 1), (seL4_Word)1u << f);
                if (err != seL4_NoError) break;
                seL4_Word copy = ut_alloc_slot();
                if (copy == seL4_CapNull) { err = seL4_NotEnoughMemory; break; }
                err = seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, 64u,
                    seL4_CapInitThreadCNode, g_framebuffer_frames[f], 64u, seL4_AllRights);
                if (err == seL4_NoError)
                    err = pd_vspace_map_device_frame(vspace, copy,
                        AOS_FB_SHMEM_VA + f * AOS_FB_CLIENT_STRIDE);
            }
            if (i == fb_service) {
                for (uint32_t f = 0; f < FB_ARENA_FRAMES && err == seL4_NoError; ++f)
                    err = pd_vspace_map_device_frame(vspace, g_framebuffer_arena[f],
                        AOS_FB_ARENA_VA + f * AOS_FB_CLIENT_STRIDE);
            }
            if (err != seL4_NoError) {
                dbg_puts("[rt] framebuffer queue/capability grant failed; refusing PD start\n");
                continue;
            }
        }
#endif
        if (serial_virt_index != SYSTEM_MAX_PDS) {
            seL4_Error signal_err = seL4_NoError;
            if (pd_is_guest_vmm(pd) || pd_is_serial_frontend(pd) ||
                pd->self_svc_id == SVC_ID_OPERATOR_SESSION) {
                seL4_Word badge = pd_is_guest_vmm(pd) ?
                    (1u << (pd_is_secondary_guest_vmm(pd) ? 1u : 0u)) :
                    pd->self_svc_id == SVC_ID_OPERATOR_SESSION ?
                    SERIAL_VIRT_OPERATOR_WAKE_BADGE : SERIAL_VIRT_FRONTEND_WAKE_BADGE;
                signal_err = seL4_CNode_Mint(pd_cnode,
                    PD_CNODE_SLOT_SERIAL_VIRT_NOTIFY, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_pd_notifications[serial_virt_index],
                    64u, seL4_CapRights_new(0, 0, 0, 1), badge);
            } else if (pd->self_svc_id == SVC_ID_SERIAL_VIRT) {
                for (uint32_t v = 0; v < sys->pd_count && signal_err == seL4_NoError; v++) {
                    if (!pd_is_guest_vmm(&sys->pds[v]) &&
                        sys->pds[v].self_svc_id != SVC_ID_OPERATOR_SESSION) continue;
                    seL4_Word slot = sys->pds[v].self_svc_id == SVC_ID_OPERATOR_SESSION ?
                        PD_CNODE_SLOT_SERIAL_OPERATOR_NOTIFY : pd_is_secondary_guest_vmm(&sys->pds[v]) ?
                        PD_CNODE_SLOT_SERIAL_SECONDARY_NOTIFY :
                        PD_CNODE_SLOT_SERIAL_PRIMARY_NOTIFY;
                    signal_err = seL4_CNode_Mint(pd_cnode, slot, pd->cnode_size_bits,
                        seL4_CapInitThreadCNode, g_pd_notifications[v], 64u,
                        seL4_CapRights_new(0, 0, 0, 1), SERIAL_VIRT_VMM_WAKE_BADGE);
                }
            }
            if (signal_err != seL4_NoError) {
                dbg_puts("[rt] serial signal grant failed; refusing PD start\n");
                continue;
            }
            if (pd->self_svc_id == SVC_ID_OPERATOR_SESSION &&
                seL4_CNode_Copy(pd_cnode, PD_CNODE_SLOT_OPERATOR_WAIT, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_pd_notifications[i], 64u,
                    seL4_CapRights_new(0, 0, 1, 0)) != seL4_NoError) {
                dbg_puts("[rt] operator receive grant failed; refusing PD start\n");
                continue;
            }
        }

        if (native_net_index != SYSTEM_MAX_PDS && net_virt_index != SYSTEM_MAX_PDS &&
            (i == native_net_index || i == net_virt_index)) {
            uint32_t peer = i == native_net_index ? net_virt_index : native_net_index;
            seL4_Word slot = i == native_net_index ? PD_CNODE_SLOT_NET_VIRT_NOTIFY :
                PD_CNODE_SLOT_NET_NATIVE_NOTIFY;
            if (seL4_CNode_Mint(pd_cnode, slot, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_pd_notifications[peer], 64u,
                    seL4_CapRights_new(0, 0, 0, 1), NET_VIRT_NATIVE_WAKE_BADGE) != seL4_NoError) {
                dbg_puts("[rt] native network wake grant failed; refusing PD start\n");
                continue;
            }
            if (i == native_net_index &&
                seL4_CNode_Copy(pd_cnode, PD_CNODE_SLOT_NATIVE_NET_WAIT, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_pd_notifications[i], 64u,
                    seL4_CapRights_new(0, 0, 1, 0)) != seL4_NoError) {
                dbg_puts("[rt] native network wait grant failed; refusing PD start\n");
                continue;
            }
        }

        if (net_virt_index != SYSTEM_MAX_PDS) {
            seL4_Error signal_err = seL4_NoError;
            if (pd->self_svc_id == SVC_ID_NET_PD) {
                signal_err = seL4_CNode_Mint(pd_cnode,
                    PD_CNODE_SLOT_NET_VIRT_NOTIFY, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_pd_notifications[net_virt_index],
                    64u, seL4_CapRights_new(0, 0, 0, 1), NET_VIRT_DRIVER_WAKE_BADGE);
            } else if (pd_is_guest_vmm(pd)) {
                signal_err = seL4_CNode_Mint(pd_cnode,
                    PD_CNODE_SLOT_NET_VIRT_NOTIFY, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_pd_notifications[net_virt_index],
                    64u, seL4_CapRights_new(0, 0, 0, 1),
                    1u << (pd_is_secondary_guest_vmm(pd) ? 1u : 0u));
            } else if (pd->self_svc_id == SVC_ID_NET_VIRT) {
                for (uint32_t v = 0; v < sys->pd_count && signal_err == seL4_NoError; v++) {
                    if (!pd_is_guest_vmm(&sys->pds[v])) continue;
                    seL4_Word slot = pd_is_secondary_guest_vmm(&sys->pds[v]) ?
                        PD_CNODE_SLOT_NET_SECONDARY_NOTIFY : PD_CNODE_SLOT_NET_PRIMARY_NOTIFY;
                    signal_err = seL4_CNode_Mint(pd_cnode, slot, pd->cnode_size_bits,
                        seL4_CapInitThreadCNode, g_pd_notifications[v], 64u,
                        seL4_CapRights_new(0, 0, 0, 1), NET_VIRT_VMM_WAKE_BADGE);
                }
            }
            if (signal_err != seL4_NoError) {
                dbg_puts("[rt] network signal grant failed; refusing PD start\n");
                continue;
            }
        }

        if (blk_virt_index != SYSTEM_MAX_PDS) {
            seL4_Error signal_err = seL4_NoError;
            if (pd_is_guest_vmm(pd)) {
                signal_err = seL4_CNode_Mint(pd_cnode,
                    PD_CNODE_SLOT_BLK_VIRT_NOTIFY, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_pd_notifications[blk_virt_index],
                    64u, seL4_CapRights_new(0, 0, 0, 1),
                    1u << (pd_is_secondary_guest_vmm(pd) ? 1u : 0u));
            } else if (pd->self_svc_id == SVC_ID_BLK_VIRT) {
                for (uint32_t v = 0; v < sys->pd_count && signal_err == seL4_NoError; v++) {
                    if (!pd_is_guest_vmm(&sys->pds[v])) continue;
                    seL4_Word slot = pd_is_secondary_guest_vmm(&sys->pds[v]) ?
                        PD_CNODE_SLOT_BLK_SECONDARY_NOTIFY : PD_CNODE_SLOT_BLK_PRIMARY_NOTIFY;
                    signal_err = seL4_CNode_Mint(pd_cnode, slot, pd->cnode_size_bits,
                        seL4_CapInitThreadCNode, g_pd_notifications[v], 64u,
                        seL4_CapRights_new(0, 0, 0, 1), BLK_VIRT_VMM_WAKE_BADGE);
                }
            }
            if (signal_err != seL4_NoError) {
                dbg_puts("[rt] block signal grant failed; refusing PD start\n");
                continue;
            }
        }

        /* ── 4g: Distribute initial endpoint caps into PD's CNode ──────── */
        /*
         * For each endpoint spec in pd->init_eps, look up (or lazily
         * allocate) the service endpoint and mint a badged copy into the
         * PD's CNode slot.
         *
         * Badge encoding: bits[63:48] = service_id, bits[47:32] = pd_index.
         * This allows the server to extract the caller's PD identity from
         * the badge on every IPC.
         */
        for (uint32_t e = 0u; e < pd->init_ep_count; e++) {
            const pd_init_ep_t *ep_spec = &pd->init_eps[e];
            seL4_CPtr service_ep = ep_alloc_for_service(ep_spec->service_id);
            if (service_ep == seL4_CapNull) {
                continue;
            }
            seL4_Word badge = ((uint64_t)ep_spec->service_id << 48u) |
                              ((uint64_t)i                   << 32u);
            if (pd_is_guest_vmm(pd) &&
                (ep_spec->service_id == SVC_ID_NET_VIRT ||
                 ep_spec->service_id == SVC_ID_BLK_VIRT ||
                 ep_spec->service_id == SVC_ID_SERIAL_VIRT)) {
                badge = virt_client_badge(pd_is_secondary_guest_vmm(pd) ? 1u : 0u);
            } else if (i == native_net_index &&
                       ep_spec->service_id == SVC_ID_NET_VIRT) {
                badge = VIRT_NET_BADGE_NATIVE;
            } else if (pd->self_svc_id == SVC_ID_CC_PD &&
                       ep_spec->service_id == SVC_ID_NET_VIRT) {
                badge = VNET_CONTROL_BADGE;
            } else if (pd_is_serial_frontend(pd) &&
                       ep_spec->service_id == SVC_ID_SERIAL_VIRT) {
                badge = SERIAL_VIRT_FRONTEND_BADGE;
            } else if (pd->self_svc_id == SVC_ID_OPERATOR_SESSION &&
                       ep_spec->service_id == SVC_ID_SERIAL_VIRT) {
                badge = SERIAL_VIRT_OPERATOR_BADGE;
            }
            seL4_Error ep_mint_err;
#ifdef AGENTOS_PC99_IPC
            if (i >= PC99_CLIENT_INDEX && i < PC99_DOMAIN_COUNT) {
                if (ep_spec->service_id != SVC_ID_ENTROPY_PD) return;
#ifdef AGENTOS_PC99_RECYCLE
                if (i == PC99_CLIENT_INDEX) badge = PC99_GENERATION_BADGE(cycle.generation);
#endif
                ep_mint_err = seL4_CNode_Mint(pd_cnode, ep_spec->cnode_slot,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, service_ep,
                    64u, seL4_CapRights_new(1, 0, 0, 1), badge);
                if (ep_mint_err != seL4_NoError) return;
            } else
#endif
            ep_mint_err = ep_mint_badge(service_ep, badge,
                           pd_cnode, ep_spec->cnode_slot,
                           pd->cnode_size_bits);
            if (ep_mint_err == seL4_NoError) {
                /*
                 * Record the grant against the receiving PD, not root: this
                 * is "who holds authority to call this service", so one
                 * endpoint object legitimately appears against several
                 * domains here -- that is not double counting, it is every
                 * domain that was minted a (possibly differently badged)
                 * cap to the same underlying service endpoint.
                 */
                cap_acct_record(seL4_CapNull, service_ep, seL4_EndpointObject,
                                i, pd->name);
            }
        }

        if (pd->self_svc_id == SVC_ID_SERIAL_VIRT ||
            pd->self_svc_id == SVC_ID_NET_VIRT ||
            pd->self_svc_id == SVC_ID_BLK_VIRT ||
            pd->self_svc_id == SVC_ID_INPUT_VIRT ||
            pd->self_svc_id == SVC_ID_FRAMEBUFFER_QUEUE) {
            if (pd->cnode_size_bits != AOS_QUEUE_SERVICE_CNODE_BITS ||
                seL4_CNode_Copy(pd_cnode, AOS_QUEUE_SERVICE_CNODE, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, pd_cnode, 64u, seL4_AllRights) != seL4_NoError ||
                seL4_CNode_Copy(pd_cnode, AOS_QUEUE_SERVICE_VSPACE, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, vspace, 64u, seL4_AllRights) != seL4_NoError) {
                dbg_puts("[rt] queue reconstruction authority failed\n");
                return;
            }
        }

#ifdef AGENTOS_CAP_LEND_TEST
        /*
         * T5 cap-lend demonstration pair (test image only; see
         * tests/cap-lend/{lender,borrower}_pd.c and cap_lend_test.h).
         * Both PDs need a self-reference to their own CNode and VSpace --
         * the same pattern as the queue-service block just above (and
         * AOS_GUEST_RAM_SELF_CNODE elsewhere) -- because aos_cap_lend()
         * and aos_cap_lend_revoke() operate on capabilities in the
         * caller's own CSpace and need a root argument to name it, and
         * each PD maps its own frame rather than having a service PD do
         * it on their behalf.
         */
        if (name_eq(pd->name, "cap_lend_lender") ||
            name_eq(pd->name, "cap_lend_borrower")) {
            if (pd->cnode_size_bits != AOS_CAP_LEND_CNODE_BITS ||
                seL4_CNode_Copy(pd_cnode, AOS_CAP_LEND_SELF_CNODE_SLOT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, pd_cnode,
                    64u, seL4_AllRights) != seL4_NoError ||
                seL4_CNode_Copy(pd_cnode, AOS_CAP_LEND_SELF_VSPACE_SLOT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, vspace,
                    64u, seL4_AllRights) != seL4_NoError) {
                dbg_puts("[rt] cap-lend self-reference grant failed; refusing PD start\n");
                continue;
            }
        }
        /*
         * Task 3 target-proof synchronisation: grant each PD its half of
         * the two Notification objects described in cap_lend_test.h above
         * AOS_CAP_LEND_DONE_NTFN_SLOT / AOS_CAP_LEND_REVOKED_NTFN_SLOT.
         * Allocated once (first PD of the pair to reach this point; the
         * second finds the caps already non-null and skips straight to
         * granting). Rights are asymmetric and non-overlapping per PD: the
         * lender can only Wait on "done" and only Signal "revoked"; the
         * borrower is the mirror image. Neither side can forge the other
         * half of the handshake with what it's given here.
         */
        if (name_eq(pd->name, "cap_lend_lender") ||
            name_eq(pd->name, "cap_lend_borrower")) {
            if (g_cap_lend_done_ntfn == seL4_CapNull &&
                (ut_alloc_cap(seL4_NotificationObject, seL4_NotificationBits,
                    &g_cap_lend_done_ntfn) != seL4_NoError ||
                 ut_alloc_cap(seL4_NotificationObject, seL4_NotificationBits,
                    &g_cap_lend_revoked_ntfn) != seL4_NoError)) {
                dbg_puts("[rt] cap-lend sync notification allocation failed; refusing PD start\n");
                continue;
            }
            int cap_lend_is_lender = name_eq(pd->name, "cap_lend_lender");
            /* Wait rights = AllowRead, Signal rights = AllowWrite (seL4
             * Notification cap right semantics; same encoding the
             * framebuffer peer-notify block above uses). */
            seL4_CapRights_t done_rights =
                seL4_CapRights_new(0, 0, cap_lend_is_lender ? 1 : 0, cap_lend_is_lender ? 0 : 1);
            seL4_CapRights_t revoked_rights =
                seL4_CapRights_new(0, 0, cap_lend_is_lender ? 0 : 1, cap_lend_is_lender ? 1 : 0);
            if (seL4_CNode_Copy(pd_cnode, AOS_CAP_LEND_DONE_NTFN_SLOT, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_cap_lend_done_ntfn, 64u, done_rights) != seL4_NoError ||
                seL4_CNode_Copy(pd_cnode, AOS_CAP_LEND_REVOKED_NTFN_SLOT, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_cap_lend_revoked_ntfn, 64u, revoked_rights) != seL4_NoError) {
                dbg_puts("[rt] cap-lend sync notification grant failed; refusing PD start\n");
                continue;
            }
        }
        /*
         * The object being lent: a single 4K frame, retyped into the root
         * task's own CNode, mapped into cap_lend_lender's VSpace at
         * AOS_CAP_LEND_FRAME_VA (pd_vspace_map_device_frame installs
         * whatever intermediate page tables that VA needs -- a PD thread
         * cannot do this itself, since it holds no Untyped capability to
         * create page-table objects from), and only THEN moved into
         * cap_lend_lender's own CNode at AOS_CAP_LEND_FRAME_SLOT (full
         * rights -- a fresh Untyped retype always grants seL4_AllRights;
         * seL4_CNode_Move, unlike Copy, preserves the existing mapping, so
         * the frame arrives already usable). This PD owns it outright;
         * nothing else in the system holds a capability to it until
         * aos_cap_lend() mints a reduced-rights derivative from it. Same
         * map-then-move order serial_pd's UART frame handoff uses above.
         */
        if (name_eq(pd->name, "cap_lend_lender")) {
            seL4_CPtr frame_cap = seL4_CapNull;
            seL4_Error frame_err = ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &frame_cap);
            if (frame_err == seL4_NoError) {
                frame_err = pd_vspace_map_device_frame(vspace, frame_cap,
                    AOS_CAP_LEND_FRAME_VA);
            }
            if (frame_err == seL4_NoError) {
                frame_err = seL4_CNode_Move(pd_cnode, AOS_CAP_LEND_FRAME_SLOT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, frame_cap, 64u);
            }
            if (frame_err != seL4_NoError) {
                dbg_puts("[rt] cap-lend frame retype/map/move failed; refusing PD start\n");
                continue;
            }
        }
        /*
         * cap_lend_borrower does not receive its frame until runtime (over
         * IPC from the lender, into AOS_CAP_LEND_BORROWER_RECV_SLOT) and so
         * cannot be pre-mapped the way the lender's frame is above. But the
         * borrower's own seL4_ARCH_Page_Map of that received derivative
         * (in borrower_pd.c) would hit exactly the same missing-page-table
         * problem the lender's frame would have hit -- a PD thread cannot
         * install page-table objects, only the root task can (it alone
         * holds Untyped memory). So prime the page-table hierarchy at
         * AOS_CAP_LEND_FRAME_VA in the borrower's VSpace now, with a
         * throwaway scratch frame: map it (forcing every missing
         * intermediate page table into existence), then unmap it --
         * unmapping removes only the leaf frame mapping, the page-table
         * objects it forced into being remain mapped into the VSpace. The
         * borrower's later Page_Map of its actual received derivative then
         * needs no new page tables and succeeds on the first attempt.
         */
        if (name_eq(pd->name, "cap_lend_borrower")) {
            seL4_CPtr scratch_cap = seL4_CapNull;
            seL4_Error scratch_err = ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &scratch_cap);
            if (scratch_err == seL4_NoError) {
                scratch_err = pd_vspace_map_device_frame(vspace, scratch_cap,
                    AOS_CAP_LEND_FRAME_VA);
            }
            if (scratch_err != seL4_NoError) {
                dbg_puts("[rt] cap-lend borrower page-table priming failed; refusing PD start\n");
                continue;
            }
            (void)seL4_ARCH_Page_Unmap(scratch_cap);
            (void)seL4_CNode_Delete(seL4_CapInitThreadCNode, scratch_cap, 64u);
        }
#endif

#ifdef AGENTOS_CHILD_SPAWN_TEST
        /*
         * T6 run-time child-domain-creation demonstration (test image
         * only; see tests/child-spawn/parent_pd.c and
         * child_spawn_contract.h). child_spawn_parent is granted exactly
         * what the T6 plan's Scope section calls for and nothing else:
         *
         *   - self-references to its own CNode/VSpace/TCB (same pattern
         *     as the cap-lend pair above) so it can retype into and
         *     operate on its own CSpace and use its own TCB (mcp=255,
         *     set by root for every PD -- see pd_tcb.c) as the
         *     SetSchedParams authority for its child;
         *   - ONE untyped pool, which is the ONLY source
         *     aos_child_spawn() retypes the child's CNode, VSpace, page
         *     tables, frames, TCB and (MCS) SchedContext from;
         *   - an ASID-pool slice and (MCS only) a SchedControl
         *     capability -- the two things a child domain needs that are
         *     NOT Untyped-derived, so a retype from the pool alone could
         *     never produce them (see child_spawn.h's file header).
         *
         * No guest, device, or queue-service authority. This PD's only
         * interesting capability is the single untyped pool below.
         */
        if (name_eq(pd->name, "child_spawn_parent")) {
            if (pd->cnode_size_bits != AOS_CHILD_SPAWN_PARENT_CNODE_BITS ||
                seL4_CNode_Copy(pd_cnode, AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, pd_cnode,
                    64u, seL4_AllRights) != seL4_NoError ||
                seL4_CNode_Copy(pd_cnode, AOS_CHILD_SPAWN_SELF_VSPACE_SLOT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, vspace,
                    64u, seL4_AllRights) != seL4_NoError ||
                seL4_CNode_Copy(pd_cnode, AOS_CHILD_SPAWN_SELF_TCB_SLOT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, tr.tcb_cap,
                    64u, seL4_AllRights) != seL4_NoError) {
                dbg_puts("[rt] child-spawn self-reference grant failed; refusing PD start\n");
                continue;
            }

            seL4_CPtr child_spawn_pool = seL4_CapNull;
            seL4_CPtr child_spawn_asid_pool = seL4_CapNull;
            if (ut_alloc_cap(seL4_UntypedObject, AOS_CHILD_SPAWN_POOL_BITS,
                    &child_spawn_pool) != seL4_NoError ||
                create_guest_asid_pool(&child_spawn_asid_pool) != seL4_NoError) {
                dbg_puts("[rt] child-spawn pool/ASID allocation failed; refusing PD start\n");
                continue;
            }
            if (seL4_CNode_Move(pd_cnode, AOS_CHILD_SPAWN_POOL_SLOT, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, child_spawn_pool, 64u) != seL4_NoError ||
                seL4_CNode_Move(pd_cnode, AOS_CHILD_SPAWN_ASID_POOL_SLOT, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, child_spawn_asid_pool, 64u) != seL4_NoError) {
                dbg_puts("[rt] child-spawn pool/ASID delegation failed; refusing PD start\n");
                continue;
            }
#ifdef CONFIG_KERNEL_MCS
#ifdef AGENTOS_CHILD_REUSE_SC
            /* Exception to the ordinary delegation above. Allocate outside
             * the revocable pool and configure exactly once, before launch. */
            seL4_CPtr child_sc = seL4_CapNull;
            if (ut_alloc_cap(seL4_SchedContextObject, seL4_MinSchedContextBits,
                             &child_sc) != seL4_NoError ||
                seL4_SchedControl_ConfigureFlags(schedcontrol_for_node(bi, sched_node_for_pd(pd)),
                    child_sc, AOS_CHILD_REUSE_BUDGET_US, AOS_CHILD_REUSE_PERIOD_US,
                    0u, 0u, 0u) != seL4_NoError ||
                seL4_CNode_Move(pd_cnode, AOS_CHILD_REUSE_SC_SLOT, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, child_sc, 64u) != seL4_NoError) {
                dbg_puts("[rt] child-spawn retained context failed; refusing PD start\n");
                continue;
            }
#ifdef AGENTOS_TRACE_BATCH
            ++retained_children;
#endif
#else
            if (seL4_CNode_Copy(pd_cnode, AOS_CHILD_SPAWN_SCHEDCONTROL_SLOT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode,
                    schedcontrol_for_node(bi, sched_node_for_pd(pd)), 64u,
                    seL4_AllRights) != seL4_NoError) {
                dbg_puts("[rt] child-spawn SchedControl grant failed; refusing PD start\n");
                continue;
            }
#endif
#endif

            /*
             * Fault-handler delegation for the child-spawn demo.
             *
             * Until v0.6.0 root minted a badged copy of its OWN fault
             * endpoint into the parent's CNode here, for the parent to
             * install on its child's TCB. That handed the parent send
             * rights on the very endpoint root's fault oracle listens on,
             * so the Probe 2 marker asserted only the SHAPE of a fault
             * IPC; a seL4_Send with the same badge, label and MRs would
             * have satisfied it.
             *
             * Minting that copy WITHOUT send rights does not work, and
             * this was measured rather than assumed: seL4's MCS
             * validFaultHandler() (src/object/tcb.c) requires a
             * fault-handler capability to carry Send plus Grant or
             * GrantReply, and with a seL4_CapRights_new(1,1,1,0) mint the
             * parent's seL4_TCB_SetSchedParams failed with
             * seL4_InvalidCapability at child_spawn.c's STEP_SCHED_PARAMS.
             *
             * So the badged fault endpoint stays in ROOT's CSpace and root
             * performs the install itself. The parent gets a Send+Grant
             * capability on a SEPARATE endpoint object -- the installer
             * endpoint -- over which it hands root its freshly created
             * child's TCB capability. Root answers that one request, from
             * its own CSpace, with seL4_TCB_SetSchedParams. See
             * child_spawn_contract.h's AOS_CHILD_SPAWN_INSTALL_EP_SLOT for
             * what this does and does not buy.
             *
             * The installer endpoint is minted with Grant because the
             * request carries a capability. Grant on THIS object lets the
             * parent send caps to root; it conveys nothing at all on
             * g_fault_ep, which is a different object the parent never
             * sees.
             */
            if (ut_alloc_cap(seL4_EndpointObject, 0u,
                             &g_child_spawn_install_ep) != seL4_NoError ||
                ut_alloc_cap(seL4_ReplyObject, 0u,
                             &g_child_spawn_install_reply) != seL4_NoError ||
                g_fault_ep == seL4_CapNull) {
                dbg_puts("[rt] child-spawn installer endpoint allocation failed; refusing PD start\n");
                continue;
            }
            g_child_spawn_fault_ep = ut_alloc_slot();
            g_child_spawn_install_recv = ut_alloc_slot();
            seL4_CPtr child_spawn_install_grant = ut_alloc_slot();
            if (g_child_spawn_fault_ep == seL4_CapNull ||
                g_child_spawn_install_recv == seL4_CapNull ||
                child_spawn_install_grant == seL4_CapNull ||
                seL4_CNode_Mint(seL4_CapInitThreadCNode, g_child_spawn_fault_ep, 64u,
                    seL4_CapInitThreadCNode, g_fault_ep, 64u, seL4_AllRights,
                    AOS_CHILD_SPAWN_PROBE_BADGE) != seL4_NoError ||
                seL4_CNode_Mint(seL4_CapInitThreadCNode, child_spawn_install_grant, 64u,
                    seL4_CapInitThreadCNode, g_child_spawn_install_ep, 64u,
                    seL4_CapRights_new(1u, 1u, 0u, 1u) /* grant+grantreply+send,
                                                        * NOT receive */,
                    AOS_CHILD_SPAWN_INSTALL_BADGE) != seL4_NoError ||
                seL4_CNode_Move(pd_cnode, AOS_CHILD_SPAWN_INSTALL_EP_SLOT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode,
                    child_spawn_install_grant, 64u) != seL4_NoError) {
                dbg_puts("[rt] child-spawn installer endpoint grant failed; refusing PD start\n");
                continue;
            }
        }
#endif

        /* ── 4g.4: Distribute device MMIO frame caps ────────────────────────
         * For each device_frame_desc_t, find the device untyped covering its
         * physical address, retype it as a 4K page frame, and install the cap
         * directly into the PD's CNode at the specified slot.              */
        for (uint8_t j = 0u; j < pd->device_frame_count; j++) {
            const device_frame_desc_t *df = &pd->device_frames[j];
            seL4_Error df_err;

            /*
             * The root task already retyped and mapped PL011 for bounded
             * bootstrap output.  Transfer that exact cap to serial_pd:
             * unmap it from root, map it in the driver VSpace, then move the
             * cap into the driver's CSpace.  Retyping a second frame would
             * leave an illicit root alias and fail once the 4K device untyped
             * is exhausted.
             */
            if (name_eq(pd->name, "serial_pd") &&
                df->paddr == AGENTOS_UART_PA &&
                g_uart_frame_cap != seL4_CapNull) {
                (void)seL4_ARCH_Page_Unmap(g_uart_frame_cap);
                /*
                 * Null every register pointer dbg_puts() guards on, for
                 * EVERY architecture's UART — not just the PL011 pair.
                 * dbg_puts() picks its guard by #ifdef (g_uart_thr on
                 * RISC-V's NS16550A, g_uart_dr on PL011), so leaving the
                 * other architecture's pointers non-NULL means the guard
                 * still passes after the frame has been unmapped and the
                 * next debug print spins on an unmapped VA.
                 */
                g_uart_dr = (volatile uint32_t *)0;
                g_uart_fr = (volatile uint32_t *)0;
#if defined(__riscv)
                g_uart_thr = (volatile uint8_t *)0;
                g_uart_lsr = (volatile uint8_t *)0;
#endif

                df_err = pd_vspace_map_device_frame(vspace,
                                                     g_uart_frame_cap,
                                                     AGENTOS_UART_VA);
                seL4_Error move_err = seL4_CNode_Move(
                    pd_cnode,
                    (seL4_Word)df->cnode_slot,
                    (seL4_Word)pd->cnode_size_bits,
                    seL4_CapInitThreadCNode,
                    (seL4_Word)g_uart_frame_cap,
                    64u);
                if (move_err != seL4_NoError) {
                    (void)seL4_CNode_Delete(seL4_CapInitThreadCNode,
                                            (seL4_Word)g_uart_frame_cap,
                                            64u);
                    df_err = move_err;
                }
                g_uart_frame_cap = seL4_CapNull;
            } else {
                df_err = ut_alloc_device_frame(
                    (seL4_Word)df->paddr,
                    pd_cnode,
                    (seL4_Word)df->cnode_slot
                );
            }
            if (df_err != seL4_NoError) {
                dbg_puts("[root] WARN: device frame retype failed: ");
                dbg_puts(df->name);
                dbg_puts("\n");
            }
        }

        /* ── 4g.4.5: Map large anonymous RAM regions into the PD's VSpace ─── */
        /*
         * For each memory_region_desc_t, allocate 2 MB large pages from the
         * untyped pool and map them at [mr->vaddr, mr->vaddr+mr->size) in the
         * PD's VSpace.  Frame caps are retained in the root task's CNode to
         * maintain mappings for each profile-backed VMM guest RAM window. */
        for (uint8_t j = 0u; j < pd->mr_count; j++) {
            const memory_region_desc_t *mr = &pd->memory_regions[j];
            seL4_Error mr_err;
#if defined(__aarch64__)
            if (pd_is_guest_vmm(pd) &&
                name_eq(mr->name, "guest_ram")) {
                /*
                 * Guest RAM frames were reserved before PD ELF loading, while
                 * large aligned untypeds were still available. Fail fast if a
                 * reservation is missing; never enter the hour-scale 4 KiB
                 * fallback for GiB-sized guests.
                 * Emulated VirtIO translates every queue and payload GPA.
                 */
                const guest_ram_reservation_t *reservation =
                    guest_ram_reservation_for(i, j);
                if (reservation == NULL) {
                    mr_err = seL4_NotEnoughMemory;
                } else {
                    seL4_Word guest_gpa =
                        !pd_is_secondary_guest_vmm(pd)
                            ? AOS_PRIMARY_GUEST_GPA_BASE
                            : AOS_SECONDARY_GUEST_GPA_BASE;
                    mr_err = map_guest_ram_reservation(
                        reservation, pd_cnode, pd->cnode_size_bits,
                        vspace, guest_vspace,
                        (seL4_Word)mr->vaddr, guest_gpa,
                        (int)mr->writable);
                }
            } else
#endif
            {
                mr_err = pd_vspace_map_region(
                    vspace,
                    (seL4_Word)mr->vaddr,
                    (size_t)mr->size,
                    (int)mr->writable
                );
            }
            if (mr_err != seL4_NoError) {
                dbg_puts("[root] WARN: memory region map failed: ");
                dbg_puts(mr->name);
                dbg_puts(" err=");
                dbg_hex((seL4_Word)mr_err);
                dbg_puts("\n");
                /* Never start a VMM with partial mappings or missing pool
                 * authority. Root provisioning is an all-or-stop boundary. */
                if (pd_is_guest_vmm(pd) && name_eq(mr->name, "guest_ram"))
                    return;
            }
        }

#ifdef __aarch64__
        seL4_Error serial_err = seL4_NoError;
        if (pd->self_svc_id == SVC_ID_SERIAL) {
            serial_err = map_serial_driver(vspace, sys);
        } else if (serial_frames[i]) {
            serial_err = map_frame_copy(vspace, serial_frames[i], SERIAL_SHMEM_VA, 1);
        }
        if (serial_err != seL4_NoError) {
            dbg_puts("[rt] serial page mapping failed; refusing startup\n");
            return;
        }
#else
        /* Map the contract transfer page, never the UART frame, into serial
         * clients that emit boot diagnostics or console proof markers. */
        if (g_serial_shmem_frame_cap != seL4_CapNull &&
            (name_eq(pd->name, "serial_pd") || serial_client(pd))) {
            seL4_Word serial_copy = ut_alloc_slot();
            seL4_Error serial_err = seL4_NotEnoughMemory;
            if (serial_copy != seL4_CapNull) {
                serial_err = seL4_CNode_Copy(
                    seL4_CapInitThreadCNode, serial_copy, 64u,
                    seL4_CapInitThreadCNode, g_serial_shmem_frame_cap, 64u,
                    seL4_AllRights);
                if (serial_err == seL4_NoError) {
                    serial_err = pd_vspace_map_device_frame(
                        vspace, (seL4_CPtr)serial_copy, SERIAL_SHMEM_VA);
                }
            }
            dbg_puts("[rt] serial transfer page map err=");
            dbg_hex((seL4_Word)serial_err);
            dbg_puts("\n");
        }
#endif

        /* Queue ownership is architecture-independent. Only serial_virt
         * sees every client page; no client receives another client's page. */
        if (serial_virt_index != SYSTEM_MAX_PDS &&
            (pd_is_guest_vmm(pd) || pd_is_serial_frontend(pd) ||
             pd->self_svc_id == SVC_ID_OPERATOR_SESSION ||
             pd->self_svc_id == SVC_ID_SERIAL_VIRT)) {
            seL4_Error serial_err = seL4_NoError;
            for (uint32_t f = 0; f < AOS_SERIAL_FRAMES && serial_err == seL4_NoError; f++) {
                if (pd_is_guest_vmm(pd) &&
                    f != (pd_is_secondary_guest_vmm(pd) ? 1u : 0u)) continue;
                if (pd_is_serial_frontend(pd) && f != AOS_SERIAL_FRONTEND_FRAME) continue;
                if (pd->self_svc_id == SVC_ID_OPERATOR_SESSION && f != SERIAL_VIRT_OPERATOR_CLIENT) continue;
                seL4_Word copy = ut_alloc_slot();
                serial_err = seL4_NotEnoughMemory;
                if (copy != seL4_CapNull) {
                    serial_err = seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, 64u,
                        seL4_CapInitThreadCNode, g_serial_virt_frames[f], 64u, seL4_AllRights);
                    if (serial_err == seL4_NoError)
                        serial_err = pd_vspace_map_device_frame(vspace, copy,
                            AOS_SERIAL_SHMEM_VA + f * AOS_SERIAL_FRAME_SIZE);
                }
            }
            if (serial_err != seL4_NoError) {
                dbg_puts("[rt] serial page mapping failed; refusing PD start\n");
                continue;
            }
        }

        /* blk_virt maps all block pages; each VMM maps only its own client.
         * No device DMA window, private disk page or peer page enters a VMM. */
        if (blk_virt_index != SYSTEM_MAX_PDS &&
            (pd->self_svc_id == SVC_ID_BLK_VIRT || pd_is_guest_vmm(pd))) {
            seL4_Error blk_err = seL4_NoError;
            for (uint32_t f = 0; f < AOS_BLK_SHMEM_FRAMES && blk_err == seL4_NoError; f++) {
                if (pd_is_guest_vmm(pd) &&
                    f != AOS_BLK_CLIENT_BASE / AOS_BLK_SHMEM_FRAME_SIZE +
                        (pd_is_secondary_guest_vmm(pd) ? 1u : 0u)) continue;
                seL4_Word copy = ut_alloc_slot();
                blk_err = seL4_NotEnoughMemory;
                if (copy != seL4_CapNull) {
                    blk_err = seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, 64u,
                        seL4_CapInitThreadCNode, g_blk_virt_frame_caps[f], 64u, seL4_AllRights);
                    if (blk_err == seL4_NoError)
                        blk_err = pd_vspace_map_device_frame(vspace, copy,
                            AOS_BLK_SHMEM_VA + (seL4_Word)f * AOS_BLK_SHMEM_FRAME_SIZE);
                }
            }
            if (blk_err != seL4_NoError) {
                dbg_puts("[rt] block queue mapping failed; refusing PD start\n");
                continue;
            }
        }

        /* ── 4g.4.6b: Map GICv2 vCPU interface for VMM guests ───────────── */
#if defined(__aarch64__)
        /*
         * QEMU virt exposes a GICv2 CPU interface to the guest at 0x08010000.
         * On seL4 this is backed by the hardware virtual CPU interface frame
         * at 0x08040000. Without this pass-through mapping the guest faults as
         * soon as it writes GICC_PMR during IRQ setup.
         */
        if (pd_is_guest_vmm(pd)) {
#if AGENTOS_GUEST_GIC_FAILURE_PROBE == 1
            g_gic_vcpu_frame_cap = seL4_CapNull;
#endif
            if (g_gic_vcpu_frame_cap == seL4_CapNull) {
                report_guest_gic_failure("[rt] missing guest GIC vCPU frame; refusing boot\n");
                return;
            }
            seL4_Word gic_copy = ut_alloc_slot();
            seL4_Error gic_err = seL4_NotEnoughMemory;
            seL4_CPtr gic_source = g_gic_vcpu_frame_cap;
#if AGENTOS_GUEST_GIC_FAILURE_PROBE == 3
            gic_source = seL4_CapNull;
#endif
            if (gic_copy != seL4_CapNull) {
                gic_err = seL4_CNode_Copy(
                    seL4_CapInitThreadCNode, gic_copy,               64u,
                    seL4_CapInitThreadCNode, gic_source,            64u,
                    seL4_AllRights);
            }
            dbg_puts("[rt] VMM GIC vCPU CNode_Copy err=");
            dbg_hex((seL4_Word)gic_err);
            dbg_puts("\n");
            if (gic_err == seL4_NoError) {
                seL4_CPtr mapping_vspace = guest_vspace;
#if AGENTOS_GUEST_GIC_FAILURE_PROBE == 2
                mapping_vspace = seL4_CapNull;
#endif
                gic_err = pd_vspace_map_device_frame(mapping_vspace,
                                                      (seL4_CPtr)gic_copy,
                                                      GIC_VCPU_IF_VA);
            }
            dbg_puts("[rt] VMM GIC vCPU map err=");
            dbg_hex((seL4_Word)gic_err);
            dbg_puts("\n");
            if (gic_err != seL4_NoError) {
                report_guest_gic_failure("[rt] guest GIC vCPU mapping failed; refusing boot\n");
                return;
            }
#ifdef CONFIG_KERNEL_MCS
            g_guest_gic_mapping[pd_is_secondary_guest_vmm(pd) ? 1u : 0u] = gic_copy;
#endif
        }
#endif

        /* ── 4g.4.6c: Give virtio_blk sole access to host block hardware ───
         * The secondary medium below stays AArch64-only: QEMU virt RISC-V
         * has no second host block transport wired in this image. */
#if defined(__aarch64__) || defined(__riscv)
        if (name_eq(pd->name, "virtio_blk") &&
            g_host_blk_mmio_frame_cap != seL4_CapNull) {
            seL4_Word blk_mmio_copy = ut_alloc_slot();
            seL4_Error blk_err = seL4_NotEnoughMemory;
            if (blk_mmio_copy != seL4_CapNull) {
                blk_err = seL4_CNode_Copy(
                    seL4_CapInitThreadCNode, blk_mmio_copy, 64u,
                    seL4_CapInitThreadCNode, g_host_blk_mmio_frame_cap, 64u,
                    seL4_AllRights);
                if (blk_err == seL4_NoError) {
                    blk_err = pd_vspace_map_device_frame(
                        vspace, (seL4_CPtr)blk_mmio_copy,
                        AGENTOS_HOST_BLK_MMIO_VA);
                }
            }
            dbg_puts("[rt] virtio_blk host MMIO map err=");
            dbg_hex((seL4_Word)blk_err);
            dbg_puts("\n");
        }

        if (name_eq(pd->name, "virtio_blk") &&
            g_host_secondary_blk_mmio_frame_cap != seL4_CapNull) {
            seL4_Word blk_mmio_copy = ut_alloc_slot();
            seL4_Error blk_err = seL4_NotEnoughMemory;
            if (blk_mmio_copy != seL4_CapNull) {
                blk_err = seL4_CNode_Copy(
                    seL4_CapInitThreadCNode, blk_mmio_copy, 64u,
                    seL4_CapInitThreadCNode,
                    g_host_secondary_blk_mmio_frame_cap, 64u,
                    seL4_AllRights);
                if (blk_err == seL4_NoError) {
                    blk_err = pd_vspace_map_device_frame(
                        vspace, (seL4_CPtr)blk_mmio_copy,
                        AGENTOS_HOST_SECONDARY_BLK_PAGE_VA);
                }
            }
            dbg_puts("[rt] virtio_blk secondary host MMIO map err=");
            dbg_hex((seL4_Word)blk_err);
            dbg_puts("\n");
        }

#endif

        /* The driver DMA window is shared by virtio_blk and blk_virt only.
         * No VMM maps it: guest block data reaches the driver through the
         * blk_virt queues (docs/TCB.md invariant 2). */
        if (g_blk_shared_frame_cap != seL4_CapNull &&
            (name_eq(pd->name, "virtio_blk") ||
             name_eq(pd->name, "blk_virt"))) {
            seL4_Word blk_shared_copy = ut_alloc_slot();
            seL4_Error blk_err = seL4_NotEnoughMemory;
            if (blk_shared_copy != seL4_CapNull) {
                blk_err = seL4_CNode_Copy(
                    seL4_CapInitThreadCNode, blk_shared_copy, 64u,
                    seL4_CapInitThreadCNode, g_blk_shared_frame_cap, 64u,
                    seL4_AllRights);
                if (blk_err == seL4_NoError) {
                    blk_err = pd_vspace_map_device_frame(
                        vspace, (seL4_CPtr)blk_shared_copy,
                        AGENTOS_BLK_SHARED_VA);
                }
            }
            dbg_puts("[rt] ");
            dbg_puts(pd->name);
            dbg_puts(" blk shared map err=");
            dbg_hex((seL4_Word)blk_err);
            dbg_puts("\n");
            if (blk_err != seL4_NoError) {
                dbg_puts("[rt] block DMA mapping failed; refusing PD start\n");
                continue;
            }
        }

#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
        if (pd->self_svc_id == SVC_ID_VIRTIO_BLK) {
            seL4_Error err = seL4_NoError;
            for (unsigned media = 0; media < X86_HOST_BLOCK_COUNT && err == seL4_NoError; media++) {
                for (unsigned r = 0; r < AOS_VIRTIO_PCI_REGIONS && err == seL4_NoError; r++) {
                    seL4_CPtr copy = ut_alloc_slot();
                    err = seL4_NotEnoughMemory;
                    if (copy) {
                        err = seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, 64u,
                            seL4_CapInitThreadCNode, g_x86_blk_frames[media][r], 64u, seL4_AllRights);
                        if (err == seL4_NoError)
                            err = pd_vspace_map_uncached_device_frame(vspace, copy,
                                AOS_BLK_PCI_MEDIA_REGION_VA(media, r));
                    }
                }
            }
#ifdef AGENTOS_X86_SECONDARY_BLOCK
            if (err == seL4_NoError)
                err = ut_alloc_cap(seL4_NotificationObject, seL4_NotificationBits, &g_x86_blk_ready);
            if (err == seL4_NoError)
                err = seL4_CNode_Mint(pd_cnode, AOS_BLK_READY_SLOT, pd->cnode_size_bits,
                    seL4_CapInitThreadCNode, g_x86_blk_ready, 64u,
                    seL4_CapRights_new(0, 0, 0, 1), AOS_BLK_READY_BADGE);
#endif
            bool enabled = err == seL4_NoError;
            for (unsigned media = 0; media < X86_HOST_BLOCK_COUNT && enabled; media++)
                enabled = aos_x86_host_pci_enable(media ?
                    AOS_X86_HOST_SECONDARY_BLOCK : AOS_X86_HOST_BLOCK);
            if (!enabled) {
                dbg_puts("[rt] block PCI mapping/enable failed; refusing driver start\n");
                continue;
            }
            dbg_puts("[rt] x86 host block driver resources mapped\n");
        }
#endif

        /* VMMs map their own queue page, the NIC driver maps its transfer
         * page, and only net_virt maps both tiers. */
        if (g_net_shared_frame_caps[0] != seL4_CapNull &&
            (name_eq(pd->name, "net_pd") ||
             name_eq(pd->name, "net_virt") ||
             i == native_net_index ||
             pd_is_guest_vmm(pd))) {
            seL4_Error net_err = seL4_NoError;
            for (uint32_t f = 0u; f < AOS_NET_SHMEM_FRAMES && net_err == seL4_NoError; ++f) {
                if (pd_is_guest_vmm(pd) &&
                    f != (pd_is_secondary_guest_vmm(pd) ? 1u : 0u)) continue;
                if (name_eq(pd->name, "net_pd") && f != AOS_NET_DRIVER_FRAME) continue;
                if (i == native_net_index && f != AOS_NET_NATIVE_CLIENT) continue;
                seL4_Word net_shared_copy = ut_alloc_slot();
                net_err = seL4_NotEnoughMemory;
                if (net_shared_copy != seL4_CapNull) {
                    net_err = seL4_CNode_Copy(
                        seL4_CapInitThreadCNode, net_shared_copy, 64u,
                        seL4_CapInitThreadCNode, g_net_shared_frame_caps[f], 64u,
                        seL4_AllRights);
                    if (net_err == seL4_NoError) {
                        net_err = pd_vspace_map_device_frame(
                            vspace, (seL4_CPtr)net_shared_copy,
                            AGENTOS_NET_SHARED_VA + (seL4_Word)f * AOS_NET_SHMEM_FRAME_SIZE);
                    }
                }
            }
            dbg_puts("[rt] ");
            dbg_puts(pd->name);
            dbg_puts(" agentOS net shared map err=");
            dbg_hex((seL4_Word)net_err);
            dbg_puts("\n");
            if (net_err != seL4_NoError) {
                dbg_puts("[rt] network queue mapping failed; refusing PD start\n");
                continue;
            }
        }

        if (name_eq(pd->name, "net_pd")) {
            seL4_Error net_err = seL4_NotEnoughMemory;
#if defined(__aarch64__) || defined(__riscv)
            if (g_host_net_mmio_frame_cap != seL4_CapNull) {
                seL4_Word net_mmio_copy = ut_alloc_slot();
                if (net_mmio_copy != seL4_CapNull) {
                    net_err = seL4_CNode_Copy(
                        seL4_CapInitThreadCNode, net_mmio_copy, 64u,
                        seL4_CapInitThreadCNode,
                        g_host_net_mmio_frame_cap, 64u,
                        seL4_AllRights);
                    if (net_err == seL4_NoError) {
                        net_err = pd_vspace_map_device_frame(
                            vspace, (seL4_CPtr)net_mmio_copy,
                            AGENTOS_HOST_NET_MMIO_VA);
                    }
                }
            }
            dbg_puts("[rt] net_pd host MMIO map err=");
            dbg_hex((seL4_Word)net_err);
            dbg_puts("\n");
            if (net_err != seL4_NoError) continue;
#elif defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
            net_err = seL4_NoError;
            for (unsigned r = 0; r < AOS_VIRTIO_PCI_REGIONS && net_err == seL4_NoError; r++) {
                seL4_CPtr copy = ut_alloc_slot();
                net_err = seL4_NotEnoughMemory;
                if (copy) {
                    net_err = seL4_CNode_Copy(seL4_CapInitThreadCNode, copy, 64u,
                        seL4_CapInitThreadCNode, g_x86_net_frames[r], 64u, seL4_AllRights);
                    if (net_err == seL4_NoError)
                        net_err = pd_vspace_map_uncached_device_frame(vspace, copy,
                                                                    AOS_NET_PCI_REGION_VA(r));
                }
            }
            if (net_err != seL4_NoError) continue;
#else
            /*
             * No host NIC MMIO path on this target: x86_64 without
             * AGENTOS_X86_FIRMWARE_RESET, which has no PCI discovery and so
             * no BARs to map.  Skipping silently made net_pd vanish from the
             * boot log between "SC bound, starting" and the next PD with no
             * diagnostic at all; say so instead.
             */
            dbg_puts("[rt] net_pd: no host NIC MMIO path on this target; not started\n");
            continue;
#endif
            net_err = seL4_NotEnoughMemory;
            if (g_net_dma_frame_cap != seL4_CapNull) {
                seL4_Word net_dma_copy = ut_alloc_slot();
                if (net_dma_copy != seL4_CapNull) {
                    net_err = seL4_CNode_Copy(
                        seL4_CapInitThreadCNode, net_dma_copy, 64u,
                        seL4_CapInitThreadCNode, g_net_dma_frame_cap, 64u,
                        seL4_AllRights);
                    if (net_err == seL4_NoError) {
                        net_err = pd_vspace_map_device_frame(
                            vspace, (seL4_CPtr)net_dma_copy,
                            AGENTOS_NET_HOST_DMA_VA);
                    }
                }
            }
            dbg_puts("[rt] net_pd private DMA map err=");
            dbg_hex((seL4_Word)net_err);
            dbg_puts("\n");
            if (net_err != seL4_NoError) continue;
#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
            if (!aos_x86_host_pci_enable(AOS_X86_HOST_NET)) {
                dbg_puts("[rt] network PCI enable failed; refusing driver start\n");
                continue;
            }
            dbg_puts("[rt] x86 host network driver resources mapped\n");
#endif
        }

        /* ── 4g.4.6d: Give entropy_pd sole access to its private queue frame ──
         * entropy_pd has no device frame on this machine at all -- every
         * virtio-mmio slot QEMU virt exposes already belongs to
         * cc_pd/virtio_blk/net_pd, and genuinely unbacked physical memory
         * outside that aperture reliably wedges a reading thread rather
         * than faulting cleanly (see services/entropy-service/entropy_svc.c
         * and docs/TCB.md for how that was confirmed), so none is mapped
         * here. The private queue/data frame allocate_entropy_queue()
         * reserved at boot is the only thing mapped; no other PD maps it.
         * A mapping failure here does not block PD start: entropy_svc
         * detects a missing device frame or bad queue metadata at init
         * and reports AOS_ENTROPY_ERR_UNAVAILABLE rather than spinning
         * (see services/entropy-service/entropy_svc.c). */
#if defined(__aarch64__)
        if (name_eq(pd->name, "entropy_pd")) {
            seL4_Error entropy_q_err = seL4_NotEnoughMemory;
            if (g_entropy_queue_frame_cap != seL4_CapNull) {
                seL4_Word entropy_queue_copy = ut_alloc_slot();
                if (entropy_queue_copy != seL4_CapNull) {
                    entropy_q_err = seL4_CNode_Copy(
                        seL4_CapInitThreadCNode, entropy_queue_copy, 64u,
                        seL4_CapInitThreadCNode,
                        g_entropy_queue_frame_cap, 64u,
                        seL4_AllRights);
                    if (entropy_q_err == seL4_NoError) {
                        entropy_q_err = pd_vspace_map_device_frame(
                            vspace, (seL4_CPtr)entropy_queue_copy,
                            AGENTOS_ENTROPY_QUEUE_VA);
                    }
                }
            }
            dbg_puts("[rt] entropy_pd queue frame map err=");
            dbg_hex((seL4_Word)entropy_q_err);
            dbg_puts("\n");
        }
#endif

        /* ── 4g.4.7: Set up VirtIO serial transport for cc_pd ───────────────── */
        /*
         * cc_pd uses VirtIO serial (bus.2 = PA 0x0A000400) as its host socket
         * bridge.  QEMU bridges it to _build/cc_pd.sock via virtconsole.
         *
         * We map three resources into cc_pd's VSpace:
         *   1. Device page at PA 0x0A000000 (covers virtio-mmio slots 0-7) at
         *      CC_VIRTIO_MMIO_VA.  cc_pd probes slot 2 (offset +0x400).
         *   2. Three normal frames for VirtIO queue memory (desc/avail/used
         *      rings + TX/RX data buffers), mapped at fixed cc_pd CPU VAs.
         *   3. A versioned startup record at CC_VIRTIO_STARTUP_VA carrying
         *      only the three device-visible physical addresses.
         */
        if (name_eq(pd->name, "cc_pd")) {
#if defined(__x86_64__) && defined(AGENTOS_X86_CC_PCI)
            if (!provision_x86_cc(vspace)) {
                dbg_puts("[rt] CC PCI provisioning failed; refusing PD start\n");
                continue;
            }
            dbg_puts("[rt] x86 CC PCI transport resources mapped\n");
#else
            /* 1. Allocate + map VirtIO MMIO device page */
            seL4_CPtr cc_virtio_cap = seL4_CapNull;
            {
                seL4_Error ve = seL4_InvalidCapability;
                if (g_virtio_mmio_frame_cap != seL4_CapNull) {
                    seL4_Word cc_virtio_slot = ut_alloc_slot();
                    if (cc_virtio_slot != seL4_CapNull) {
                        ve = seL4_CNode_Copy(
                            seL4_CapInitThreadCNode, cc_virtio_slot,           64u,
                            seL4_CapInitThreadCNode, g_virtio_mmio_frame_cap,  64u,
                            seL4_AllRights);
                        if (ve == seL4_NoError) {
                            cc_virtio_cap = (seL4_CPtr)cc_virtio_slot;
                        }
                    } else {
                        ve = seL4_NotEnoughMemory;
                    }
                }
                if (ve == seL4_NoError && cc_virtio_cap != seL4_CapNull) {
                    ve = pd_vspace_map_device_frame(vspace, cc_virtio_cap,
                                                    CC_VIRTIO_MMIO_VA);
                }
                dbg_puts("[rt] cc_pd VirtIO page err=");
                dbg_hex((seL4_Word)ve);
                dbg_puts("\n");
            }

            /* 2. Allocate queue + buffer frames and map fixed CPU virtual
             * addresses independently from their device-visible PAs. */
            seL4_Word vq_pas[3] = {0u, 0u, 0u};
            static const seL4_Word vq_vas[3] = {
                CC_VIRTIO_QUEUE_VA,
                CC_VIRTIO_TX_BUFFER_VA,
                CC_VIRTIO_RX_BUFFER_VA,
            };
            for (uint32_t vqp = 0u; vqp < 3u; vqp++) {
                seL4_CPtr vq_cap = seL4_CapNull;
                seL4_Error ve = ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &vq_cap);
                if (ve == seL4_NoError) {
                    seL4_ARCH_Page_GetAddress_t r = seL4_ARCH_Page_GetAddress(vq_cap);
                    vq_pas[vqp] = r.paddr;
                    ve = pd_vspace_map_device_frame(vspace, vq_cap,
                                                    vq_vas[vqp]);
                }
                dbg_puts("[rt] cc_pd vq[");
                dbg_hex((seL4_Word)vqp);
                dbg_puts("] pa=");
                dbg_hex(vq_pas[vqp]);
                dbg_puts(" err=");
                dbg_hex((seL4_Word)ve);
                dbg_puts("\n");
            }

            /* 3. Startup record: map in root task, write VQ PAs, remap in cc_pd.
             * A single cap can only be mapped once; unmap from root task before
             * mapping into cc_pd's VSpace so cc_pd can read the PAs at startup. */
            seL4_CPtr cc_start_cap = seL4_CapNull;
            {
                seL4_Error ve = ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &cc_start_cap);
                if (ve == seL4_NoError) {
                    ve = pd_vspace_map_device_frame(seL4_CapInitThreadVSpace,
                                                    cc_start_cap, RT_VQ_SCRATCH_VA);
                    if (ve == seL4_NoError) {
                        volatile cc_virtio_startup_t *sp =
                            (volatile cc_virtio_startup_t *)RT_VQ_SCRATCH_VA;
                        sp->magic = CC_VIRTIO_STARTUP_MAGIC;
                        sp->version = CC_VIRTIO_STARTUP_VERSION;
                        sp->queue_pa = (uint64_t)vq_pas[0];
                        sp->tx_buffer_pa = (uint64_t)vq_pas[1];
                        sp->rx_buffer_pa = (uint64_t)vq_pas[2];
                        AGENTOS_MEMORY_FENCE();
                        seL4_ARCH_Page_Unmap(cc_start_cap);
                        seL4_Error ve2 = pd_vspace_map_device_frame(
                            vspace, cc_start_cap, CC_VIRTIO_STARTUP_VA);
                        dbg_puts("[rt] cc_pd startup PAs written remap_err=");
                        dbg_hex((seL4_Word)ve2);
                        dbg_puts("\n");
                    } else {
                        dbg_puts("[rt] WARN: cc_pd startup page map err=");
                        dbg_hex((seL4_Word)ve);
                        dbg_puts("\n");
                    }
                }
            }

#endif
        }

        /* ── 4g.4.9: EventBus ring RAM region (agentos-gom) ─────────────────
         * Map a private 2 MB RAM region at EVENTBUS_RING_VA into the event_bus
         * PD's vspace so its ring is backed on target.  Without this,
         * eventbus_ring_vaddr stays 0 (only the host unit test set it) and
         * STATUS/INIT/PUBLISH return BAD_ARG.  VA must match EVENTBUS_RING_VA in
         * services/event-bus/event_bus.c. */
        if (name_eq(pd->name, "event_bus")) {
            seL4_Error re = pd_vspace_map_region(vspace,
                                                 0x30000000UL /* EVENTBUS_RING_VA */,
                                                 0x200000u    /* 2 MB (ring uses first 256 KB) */,
                                                 1            /* writable */);
            dbg_puts("[rt] event_bus ring map err=");
            dbg_hex((seL4_Word)re);
            dbg_puts("\n");
        }

        /* ── fault_handler's private fault-ring region ────────────────────
         * Matched by name, like the event_bus ring above: fault_handler has
         * no self_svc_id (it is reached through TCB fault endpoints, not a
         * registered service), so there is no service id to match on. */
        if (name_eq(pd->name, "fault_handler")) {
            seL4_Error fe = provision_fault_ring(pd, i, vspace);
            dbg_puts("[rt] fault_handler ring map err=");
            dbg_hex((seL4_Word)fe);
            dbg_puts("\n");
            if (fe != seL4_NoError) {
                dbg_puts("[rt] fault ring provisioning failed; refusing boot\n");
                return;
            }
        }

#ifdef AGENTOS_LOG_RINGS
        if (provision_log_config(pd, i, vspace, pd_cnode, log_drain_index) != seL4_NoError) {
            dbg_puts("[rt] log provisioning failed; refusing PD start\n");
            return;
        }
#endif
        /* ── 4g.4.8: Startup record for parameterized PDs (agentos-3ev) ────── */
        /*
         * swap_slot, app_slot, wg_net, and (standalone) vibe_swap each read a
         * per-instance startup record at PD_STARTUP_RECORD_VA carrying their
         * slot id and peer/controller endpoint cap slots.  Provisioning it here
         * removes the TEMPORARY hard-coded slot 0 / NULL controller cap from
         * those wrappers.
         */
        if (pd_is_parameterized(pd->name)) {
            seL4_Error sr = provision_pd_startup_record(pd, vspace);
            dbg_puts("[rt] startup record for ");
            dbg_puts(pd->name);
            dbg_puts(" err=");
            dbg_hex((seL4_Word)sr);
            dbg_puts("\n");
        }

        /* ── 4g.5: Bind hardware IRQ handler caps into the PD's CNode ─────── */
        /*
         * For each irq_desc_t in pd->irqs[], obtain an IRQ handler cap from
         * the kernel and place it at slot (PD_IRQHANDLER_SLOT_BASE + index)
         * in the PD's CNode.  PDs with irq_count == 0 skip this step.
         */
        if (pd->irq_count > 0u) {
            boot_setup_irqs(pd, pd_cnode,
                            seL4_CapIRQControl,
                            (seL4_Word)pd->cnode_size_bits,
                            pd_ntfn_cap, i);
        }

        /* ── 4g.6: Allocate MCS reply object at slot AGENTOS_IPC_REPLY_CAP ── */
        /*
         * seL4 MCS seL4_Recv(ep, badge, reply_cap) requires a pre-allocated
         * seL4_ReplyObject in the reply_cap slot.  sel4_ipc.h reserves slot 9
         * (AGENTOS_IPC_REPLY_CAP) for this purpose in every service PD's CNode.
         * Without this, every seL4_Recv call generates a seL4_Fault_CapFault.
         */
#ifdef CONFIG_KERNEL_MCS
        {
            seL4_CPtr reply_slot = ut_alloc_slot();
            dbg_puts("[rt] reply_slot=");
            dbg_hex((seL4_Word)reply_slot);
            dbg_puts("\n");
            if (reply_slot != seL4_CapNull) {
                seL4_Error re = ut_alloc(seL4_ReplyObject,
                                         seL4_ReplyBits,
                                         seL4_CapInitThreadCNode,
                                         reply_slot,
                                         64u);
                dbg_puts("[rt] reply alloc err=");
                dbg_hex((seL4_Word)re);
                dbg_puts("\n");
                if (re == seL4_NoError) {
                    re = seL4_CNode_Copy(
                             pd_cnode,              /* dest CNode */
                             9u,                    /* dest slot (AGENTOS_IPC_REPLY_CAP) */
                             (seL4_Word)pd->cnode_size_bits,
                             seL4_CapInitThreadCNode, /* src CNode */
                             reply_slot,            /* src slot */
                             64u,
                             seL4_AllRights);
                    dbg_puts("[rt] reply copy err=");
                    dbg_hex((seL4_Word)re);
                    dbg_puts("\n");
                }
                if (re != seL4_NoError) {
                    dbg_puts("[rt] WARN: reply obj install failed: ");
                    dbg_puts(pd->name);
                    dbg_puts("\n");
                }
            }
        }
#endif /* CONFIG_KERNEL_MCS */

        /* ── 4h: Record all new caps in the accounting tree ─────────────── */
#if defined(__aarch64__) && defined(CONFIG_KERNEL_MCS)
        if (pd->self_svc_id == SVC_ID_VM_MANAGER) {
            if (pd->cnode_size_bits != AOS_GUEST_SCHED_MANAGER_BITS) return;
            seL4_CPtr authority = seL4_CapNull;
            if (ut_alloc_cap(seL4_TCBObject, 0u, &authority) != seL4_NoError ||
                seL4_TCB_SetMCPriority(authority, seL4_CapInitThreadTCB,
                    AOS_GUEST_SCHED_PRIORITY) != seL4_NoError ||
                seL4_CNode_Copy(pd_cnode, AOS_GUEST_SCHED_AUTHORITY,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, authority,
                    64u, seL4_AllRights) != seL4_NoError ||
                seL4_CNode_Copy(pd_cnode, AOS_GUEST_SCHED_MANAGER_CNODE,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, pd_cnode,
                    64u, seL4_AllRights) != seL4_NoError) {
                dbg_puts("[rt] guest scheduling manager authority failed; stopping boot\n");
                return;
            }
            for (unsigned owner = 0; owner < AOS_GUEST_SCHED_CLIENTS; owner++) {
                if (!g_guest_sched_exchange[owner]) continue;
                if (seL4_CNode_Copy(pd_cnode, AOS_GUEST_SCHED_EXCHANGE_BASE + owner,
                        pd->cnode_size_bits, seL4_CapInitThreadCNode,
                        g_guest_sched_exchange[owner], 64u, seL4_AllRights) != seL4_NoError ||
                    seL4_CNode_Copy(pd_cnode, AOS_GUEST_SCHED_CONTROL_BASE + owner,
                        pd->cnode_size_bits, seL4_CapInitThreadCNode,
                        g_guest_sched_control[owner], 64u, seL4_AllRights) != seL4_NoError) {
                    dbg_puts("[rt] guest scheduling exchange grant failed; stopping boot\n");
                    return;
                }
                if (!g_guest_gic_mapping[owner] ||
                    seL4_CNode_Move(pd_cnode, AOS_GUEST_GIC_FRAME_BASE + owner,
                        pd->cnode_size_bits, seL4_CapInitThreadCNode,
                        g_guest_gic_mapping[owner], 64u) != seL4_NoError) {
                    dbg_puts("[rt] guest GIC manager grant failed; stopping boot\n");
                    return;
                }
                g_guest_gic_mapping[owner] = seL4_CapNull;
            }
        }
#endif
        cap_acct_record(seL4_CapNull, pd_cnode, seL4_CapTableObject,   i, pd->name);
        cap_acct_record(seL4_CapNull, vspace,   seL4_ARM_VSpaceObject, i, pd->name);
#if defined(__aarch64__)
        if (guest_vspace != seL4_CapNull) {
            cap_acct_record(seL4_CapNull, guest_vspace,
                            seL4_ARM_VSpaceObject, i, pd->name);
        }
#endif
        cap_acct_record(seL4_CapNull, tr.tcb_cap, seL4_TCBObject,       i, pd->name);
        cap_acct_record(seL4_CapNull, ipc_frame,  seL4_ARM_SmallPageObject, i, pd->name);

        /* ── 4i: Mint self endpoint, write registers, and start PD thread ── */
        /*
         * If the PD has a server endpoint (self_svc_id != 0), allocate it
         * and mint an unbadged copy into the PD's CNode at SELF_EP slot.
         * The slot index is passed as arg0 (x0) so pd_main receives it
         * without a nameserver lookup.  arg1 (x1) carries the nameserver
         * endpoint slot so PDs can register on first call.
         */
        seL4_Word self_ep_slot = 0u;
#ifdef AGENTOS_PC99_IPC
        if (i == PC99_CLIENT_INDEX) {
#ifdef AGENTOS_PC99_RECYCLE
            seL4_Word report_badge = PC99_GENERATION_BADGE(cycle.generation);
            if (ut_alloc_cap(seL4_EndpointObject, 0, &report) ||
                pd_vspace_map_device_frame(vspace, cycle.page, PC99_DIRTY_ADDRESS)) return;
            ut_client_end();
            if (!pc99_page_check(&cycle, false)) return;
#else
            seL4_Word report_badge = PC99_REPORT_BADGE;
            report = ep_alloc();
#endif
            reporter = tr.tcb_cap;
            client_cnode = pd_cnode;
            if (!report || seL4_CNode_Mint(pd_cnode, PC99_REPORT_SLOT,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode, report, 64u,
                    seL4_CapRights_new(PC99_REPORT_REPLY, 0, 0, 1), report_badge) != seL4_NoError)
                return;
            cap_acct_record(seL4_CapNull, report, seL4_EndpointObject, i, pd->name);
        }
#ifdef AGENTOS_PC99_SURVIVE
        if (i == PC99_SURVIVOR_INDEX) {
            survivor.tcb = tr.tcb_cap;
            survivor.cnode = pd_cnode;
            survivor.depth = pd->cnode_size_bits;
            if (!pc99_prepare(&survivor, vspace)) return;
            cap_acct_record(seL4_CapNull, survivor.endpoint, seL4_EndpointObject, i, pd->name);
            cap_acct_record(seL4_CapNull, survivor.frame, seL4_ARM_SmallPageObject, i, pd->name);
        }
#endif
#endif
        seL4_CPtr self_ep = seL4_CapNull;
        if (pd->self_svc_id != 0u) {
            self_ep = ep_alloc_for_service((uint16_t)pd->self_svc_id);
            if (self_ep != seL4_CapNull) {
                ep_mint_badge(self_ep, 0u /* unbadged */,
                              pd_cnode, PD_CNODE_SLOT_SELF_EP,
                              pd->cnode_size_bits);
                self_ep_slot = PD_CNODE_SLOT_SELF_EP;
            }
        }

#if defined(__aarch64__)
        if (pd_is_guest_vmm(pd)) {
            seL4_Error vm_err = setup_vmm_guest_vcpu(pd,
                                                      i,
                                                      pd_cnode,
                                                      guest_vspace,
                                                      ipc_buf_cap,
                                                      ipc_buf_va,
                                                      self_ep,
                                                      bi);
            if (vm_err != seL4_NoError) {
                dbg_puts("[rt] VMM guest cap setup failed for ");
                dbg_puts(pd->name);
                dbg_puts(" err=");
                dbg_hex((seL4_Word)vm_err);
                dbg_puts("\n");
                return;
            }
#ifdef AGENTOS_CM5_WORKER_SPLIT
            _Static_assert(AOS_GUEST_CLIENT_BUDGET_US(0) == 35000u &&
                           AOS_GUEST_CLIENT_PERIOD_US(0) == 100000u,
                           "invalid worker schedule");
            if (!pd_is_secondary_guest_vmm(pd)) {
                serial_log_t *log = root_diagnostic_log();
                if (!log) return;
                serial_log_puts(log, "[rt] CM5 guest 35000/100000\n");
            }
#endif
#if defined(AGENTOS_RECEIVER_REFILLS) || defined(AGENTOS_SOURCE_REFILLS)
            _Static_assert(AOS_GUEST_SC_BITS == 10u &&
                           VMM_GUEST_PRIORITY == 150u,
                           "invalid guest refill profile");
            if (!pd_is_secondary_guest_vmm(pd)) {
                serial_log_t *log = root_diagnostic_log();
                if (!log || AOS_GUEST_EXTRA_REFILLS != 56u) return;
#ifdef AGENTOS_RECEIVER_SHORT_VCPU
                _Static_assert(VMM_SC_BUDGET_US == 2500u && VMM_SC_PERIOD_US == 10000u,
                               "invalid fast refill profile");
                serial_log_puts(log, "[rt] receiver guest extra refills 56 2500/10000\n");
#else
                _Static_assert(VMM_SC_BUDGET_US == 25000u && VMM_SC_PERIOD_US == 100000u,
                               "invalid long refill profile");
#ifdef AGENTOS_RECEIVER_GUEST40
#ifdef AGENTOS_RECEIVER_GUEST10
                _Static_assert(AOS_GUEST_CLIENT_PERIOD_US(0) == 10000u, "invalid primary period");
#ifdef AGENTOS_RECEIVER_GUEST56
#ifdef AGENTOS_RECEIVER_BLOCK2
                serial_log_puts(log, "[rt] receiver guest extra refills 56 5600/10000 secondary 2000/100000\n");
#else
                serial_log_puts(log, "[rt] receiver guest extra refills 56 5600/10000 secondary 5000/100000\n");
#endif
#else
                serial_log_puts(log, "[rt] receiver guest extra refills 56 3600/10000\n");
#endif
#else
                _Static_assert(AOS_GUEST_CLIENT_PERIOD_US(0) == 100000u, "invalid primary period");
                serial_log_puts(log, "[rt] receiver guest extra refills 56 40000/100000\n");
#endif
#else
#ifdef AGENTOS_SOURCE_SHARE45
                _Static_assert(AOS_GUEST_CLIENT_BUDGET_US(0) == 45000u &&
                               AOS_GUEST_CLIENT_BUDGET_US(1) == 5000u &&
                               AOS_GUEST_CLIENT_PERIOD_US(0) == 100000u &&
                               AOS_GUEST_CLIENT_PERIOD_US(1) == 100000u, "invalid source guest shares");
                serial_log_puts(log, "[rt] export guest extra refills 56 45000/100000 secondary 5000/100000\n");
#elif defined(AGENTOS_SOURCE_SPLIT35)
                _Static_assert(AOS_GUEST_CLIENT_BUDGET_US(0) == 35000u &&
                               AOS_GUEST_CLIENT_BUDGET_US(1) == 25000u &&
                               AOS_GUEST_CLIENT_PERIOD_US(1) == 100000u, "invalid source split");
                serial_log_puts(log, "[rt] export guest extra refills 56 35000/100000\n");
#elif defined(AGENTOS_SOURCE_VCPU50)
                _Static_assert(AOS_GUEST_CLIENT_BUDGET_US(0) == 12500u &&
                               AOS_GUEST_CLIENT_PERIOD_US(0) == 50000u &&
                               AOS_GUEST_CLIENT_BUDGET_US(1) == 25000u &&
                               AOS_GUEST_CLIENT_PERIOD_US(1) == 100000u, "invalid export cadence");
                serial_log_puts(log, "[rt] export guest extra refills 56 12500/50000\n");
#elif defined(AGENTOS_SOURCE_REFILLS)
                serial_log_puts(log, "[rt] export guest extra refills 56 25000/100000\n");
#else
                serial_log_puts(log, "[rt] receiver guest extra refills 56 25000/100000\n");
#endif
#endif
#endif
            }
#endif
#ifdef AGENTOS_RECEIVER_SHORT_VCPU
            if (!pd_is_secondary_guest_vmm(pd)) {
                serial_log_t *log = root_diagnostic_log();
                if (!log) return;
                serial_log_puts(log, "[rt] receiver primary VMM and guest 2500/10000\n");
            }
#endif
            /* Guest IPC mapping is the final root paging operation. Moving
             * these sole management caps now preserves the private allocator
             * until all page tables have been created. */
            if (seL4_CNode_Move(pd_cnode, AOS_GUEST_PAGING_POOL_CAP,
                    (uint8_t)pd->cnode_size_bits, seL4_CapInitThreadCNode,
                    guest_paging_pool, 64u) != seL4_NoError ||
                seL4_CNode_Move(pd_cnode, AOS_GUEST_ASID_POOL_CAP,
                    (uint8_t)pd->cnode_size_bits, seL4_CapInitThreadCNode,
                    guest_asid_pool, 64u) != seL4_NoError) {
                dbg_puts("[rt] private guest paging delegation failed; stopping boot\n");
                return;
            }
            unsigned owner = pd_is_secondary_guest_vmm(pd) ? 1u : 0u;
            unsigned queue_count = AOS_GUEST_QUEUE_INPUT;
#ifdef AGENTOS_GUEST_INPUT
            queue_count = AOS_GUEST_QUEUE_POOL_COUNT;
#endif
            for (unsigned kind = 0; kind < queue_count; kind++) {
                seL4_CPtr *pool = &g_guest_queue_pools[owner][kind];
                if (*pool == seL4_CapNull ||
                    seL4_CNode_Move(pd_cnode, AOS_GUEST_QUEUE_POOL_BASE + kind,
                        (uint8_t)pd->cnode_size_bits, seL4_CapInitThreadCNode,
                        *pool, 64u) != seL4_NoError) {
                    dbg_puts("[rt] private guest queue delegation failed; stopping boot\n");
                    return;
                }
                *pool = seL4_CapNull;
            }
            dbg_puts("[rt] private guest queue pools delegated to owning VMM\n");
#ifdef AGENTOS_GUEST_GRAPHICS
            for (unsigned index = 0; index < AOS_GUEST_GRAPHICS_POOL_COUNT; index++) {
                seL4_CPtr *pool = &g_guest_graphics_pools[owner][index];
                if (*pool == seL4_CapNull ||
                    seL4_CNode_Move(pd_cnode, AOS_GUEST_GRAPHICS_POOL_BASE + index,
                        (uint8_t)pd->cnode_size_bits, seL4_CapInitThreadCNode,
                        *pool, 64u) != seL4_NoError) {
                    dbg_puts("[rt] private guest graphics delegation failed; stopping boot\n");
                    return;
                }
                *pool = seL4_CapNull;
            }
#endif
        }
#endif
#if defined(__x86_64__) && defined(AGENTOS_X86_VTX)
        if (pd_is_guest_vmm(pd)) {
            seL4_Error vm_err = setup_x86_vtx_proof(pd, i, pd_cnode,
                                                     tr.tcb_cap, vspace);
            if (vm_err != seL4_NoError) {
                dbg_puts("[rt] x86 VMX EPT proof provisioning FAILED err=");
                dbg_hex((seL4_Word)vm_err);
                dbg_puts("\n");
                return;
            }
            /* Qualification reports must not compete with the VMM for
             * lifecycle calls on its service endpoint. The reporter gets
             * send authority only, without receive or capability transfer. */
            seL4_CPtr report_endpoint = seL4_CapNull;
#ifdef AGENTOS_X86_DUAL_GUEST
            /* One root-owned receiver observes either coordinator's startup
             * failure. Each sender has a root-assigned identity and no receive
             * or grant rights. Separate unconsumed receivers hide failures. */
            if (g_x86_vtx_proof_endpoint == seL4_CapNull)
                vm_err = ut_alloc_cap(seL4_EndpointObject, 0u,
                                      &g_x86_vtx_proof_endpoint);
            report_endpoint = g_x86_vtx_proof_endpoint;
            if (vm_err == seL4_NoError) {
                vm_err = seL4_CNode_Mint(pd_cnode, AOS_X86_VTX_REPORT_CAP,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode,
                    report_endpoint, 64u, seL4_CapRights_new(0u, 0u, 0u, 1u),
                    pd->self_svc_id);
            }
#else
            vm_err = ut_alloc_cap(seL4_EndpointObject, 0u, &report_endpoint);
            if (!pd_is_secondary_guest_vmm(pd))
                g_x86_vtx_proof_endpoint = report_endpoint;
            if (vm_err == seL4_NoError) {
                vm_err = seL4_CNode_Copy(pd_cnode, AOS_X86_VTX_REPORT_CAP,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode,
                    report_endpoint, 64u,
                    seL4_CapRights_new(0u, 0u, 0u, 1u));
            }
#endif
            if (vm_err != seL4_NoError) {
                dbg_puts("[rt] private VMX report endpoint setup failed; stopping boot\n");
                return;
            }
#if defined(AGENTOS_X86_USERSPACE_PROOF) || defined(AGENTOS_X86_DUAL_GUEST)
            /* Root waits here during qualification, rather than on its
             * normal fault endpoint. Fail immediately on a native VMM fault
             * instead of silently blocking both the VMM and test client. */
            seL4_CPtr fault_report = ut_alloc_slot();
            seL4_Word fault_badge = AOS_X86_LIFECYCLE_FAULT_BADGE;
#ifdef AGENTOS_X86_DUAL_GUEST
            fault_badge = AOS_X86_DUAL_FAULT_BADGE | pd->self_svc_id;
#endif
            aos_x86_runner_owner_t *runners = aos_x86_runner_owner(
                g_x86_runner_owners, X86_RUNNER_OWNER_COUNT, pd->self_svc_id);
            if (!runners || !runners->tcb[0] || !runners->tcb[1] ||
                fault_report == seL4_CapNull ||
                seL4_CNode_Mint(seL4_CapInitThreadCNode, fault_report, 64u,
                    seL4_CapInitThreadCNode, g_x86_vtx_proof_endpoint, 64u,
                    seL4_AllRights, fault_badge) != seL4_NoError ||
                seL4_TCB_SetSchedParams(tr.tcb_cap, seL4_CapInitThreadTCB,
                    255u, pd->priority, PD_SLOT_SC(i), fault_report) != seL4_NoError ||
                seL4_TCB_SetSchedParams(runners->tcb[0], seL4_CapInitThreadTCB,
                    255u, 250u, PD_SLOT_SC(runners->pd_index[0]), fault_report) != seL4_NoError ||
                seL4_TCB_SetSchedParams(runners->tcb[1], seL4_CapInitThreadTCB,
                    255u, 250u, PD_SLOT_SC(runners->pd_index[1]), fault_report) != seL4_NoError) {
                dbg_puts("[rt] lifecycle native fault reporter setup failed\n");
                return;
            }
#endif
        }
#ifdef AGENTOS_X86_USERSPACE_PROOF
        if (pd->self_svc_id == SVC_ID_X86_LIFECYCLE_PROBE) {
            /* The client can report failure without perturbing successful
             * IPC scheduling. Its badge can never satisfy the success path. */
            if (g_x86_vtx_proof_endpoint == seL4_CapNull ||
                seL4_CNode_Mint(pd_cnode, AOS_X86_VTX_REPORT_CAP,
                    pd->cnode_size_bits, seL4_CapInitThreadCNode,
                    g_x86_vtx_proof_endpoint, 64u,
                    seL4_CapRights_new(0u, 0u, 0u, 1u),
                    AOS_X86_LIFECYCLE_FAILURE_BADGE) != seL4_NoError) {
                dbg_puts("[rt] lifecycle failure reporter setup failed; stopping boot\n");
                return;
            }
        }
#endif
#endif
        {
            dbg_puts("[rt] pd entry=");
            dbg_hex(vr.entry_point);
            dbg_puts(" sp=");
            dbg_hex(vr.stack_top);
            dbg_puts("\n");
            seL4_Word nameserver_slot = 0u;
            for (unsigned e = 0; e < pd->init_ep_count; e++) {
                if (pd->init_eps[e].service_id == SVC_ID_NAMESERVER)
                    nameserver_slot = pd->init_eps[e].cnode_slot;
            }
            seL4_Error reg_err = pd_tcb_set_regs(tr.tcb_cap,
                                                   vr.entry_point,
                                                   vr.stack_top,
                                                   self_ep_slot,
                                                   nameserver_slot);
            if (reg_err != seL4_NoError) {
                dbg_puts("[rt] pd set_regs fail err=");
                dbg_hex((seL4_Word)reg_err);
                dbg_puts("\n");
            }
#ifdef AGENTOS_PC99_ADMIT
            if (reg_err != seL4_NoError) pc99_park();
#endif
            seL4_Error start_err = pd_tcb_start(tr.tcb_cap);
            if (start_err != seL4_NoError) {
                dbg_puts("[rt] pd tcb_start fail err=");
                dbg_hex((seL4_Word)start_err);
                dbg_puts(" tcb=");
                dbg_hex((seL4_Word)tr.tcb_cap);
                dbg_puts("\n");
            } else {
                dbg_puts("[rt] pd started ok\n");
#ifdef AGENTOS_PC99_MARKER
                ++started;
#endif
#if defined(__x86_64__) && defined(AGENTOS_X86_FIRMWARE_RESET)
                if (reg_err == seL4_NoError &&
                    (pd->self_svc_id == SVC_ID_X86_RUNNER ||
                     pd->self_svc_id == SVC_ID_X86_AP_RUNNER ||
                     pd->self_svc_id == SVC_ID_X86_SECONDARY_RUNNER ||
                     pd->self_svc_id == SVC_ID_X86_SECONDARY_AP_RUNNER) &&
                    !aos_x86_runner_register(g_x86_runner_owners,
                        X86_RUNNER_OWNER_COUNT, pd->self_svc_id, tr.tcb_cap, i)) {
                    dbg_puts("[rt] x86 runner ownership registration failed; stopping boot\n");
                    return;
                }
#endif
                if (reg_err == seL4_NoError && inspect_view.thread_count < AOS_INSPECT_MAX_THREADS) {
                    aos_inspect_thread_t *t = &inspect_view.threads[inspect_view.thread_count++];
                    t->pd_index = i;
                    t->prio = pd->priority;
                    t->state = AOS_INSPECT_THR_UNKNOWN;
                    for (uint32_t n = 0; n + 1 < AOS_INSPECT_NAME_LEN && pd->name[n]; n++)
                        t->name[n] = (uint8_t)pd->name[n];
                    if (pd->self_svc_id == SVC_ID_CC_PD) inspect_cc_vspace = vspace;
                    if (pd->self_svc_id == SVC_ID_OPERATOR_SESSION) inspect_operator_vspace = vspace;
                }
            }
        }
    }

    /* Publish once, before yielding to PDs. CC receives only a read mapping;
     * the frame capability stays in root, and no inspection server is added. */
    if (inspect_cc_vspace != seL4_CapNull) {
        seL4_CPtr frame = seL4_CapNull;
        if (ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &frame) != seL4_NoError ||
            pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, frame,
                                      RT_VQ_SCRATCH_VA) != seL4_NoError) {
            dbg_puts("[rt] inspect mapping failed; refusing partial boot\n");
            return;
        }
        seL4_CPtr readers[] = {inspect_cc_vspace, inspect_operator_vspace};
        for (unsigned i = 0; i < 2; i++) {
            if (!readers[i]) continue;
            seL4_CPtr reader = ut_alloc_slot();
            if (!reader || seL4_CNode_Copy(seL4_CapInitThreadCNode, reader, 64u,
                    seL4_CapInitThreadCNode, frame, 64u,
                    seL4_CapRights_new(0, 0, 1, 0)) != seL4_NoError ||
                pd_vspace_map_device_frame(readers[i], reader, AOS_INSPECT_BOOT_VA) != seL4_NoError) {
                dbg_puts("[rt] inspect reader mapping failed; refusing partial boot\n");
                return;
            }
        }
        ut_alloc_observe(&inspect_view.ut_total_bytes, &inspect_view.ut_used_bytes);
#if defined(__aarch64__)
        inspect_view.arch = AOS_INSPECT_ARCH_AARCH64;
        inspect_view.uart_pa = AGENTOS_UART_PA;
        inspect_view.virtio_net_ipa = AOS_VIRTIO_NET_GUEST_IPA;
        inspect_view.virtio_net_virq = AOS_VIRTIO_NET_VIRQ;
        inspect_view.gic_dist_pa = 0x08000000u;
        for (uint32_t i = 0; i < g_guest_ram_reservation_count; i++)
            inspect_view.guest_ram_bytes +=
                (uint64_t)g_guest_ram_reservations[i].frame_count << seL4_ARCH_LargePageBits;
#elif defined(__x86_64__)
        inspect_view.arch = AOS_INSPECT_ARCH_X86_64;
#ifdef AGENTOS_X86_FIRMWARE_RESET
        inspect_view.guest_ram_bytes = AOS_X86_FIRMWARE_RAM;
#endif
#elif defined(__riscv)
        inspect_view.arch = AOS_INSPECT_ARCH_RISCV64;
#endif
        _Static_assert(sizeof(aos_inspect_snapshot_t) <= 4096, "inspect fits one page");
        if (aos_inspect_fill((aos_inspect_snapshot_t *)RT_VQ_SCRATCH_VA,
                             &inspect_view) != AOS_INSPECT_OK) {
            dbg_puts("[rt] inspect observation invalid; refusing partial boot\n");
            return;
        }
        if (seL4_ARCH_Page_Unmap(frame) != seL4_NoError) return;
    }

    /*
     * Publish the boot authority snapshot beside the inspect page: a ledger
     * of what root recorded granting to each protection domain, by
     * capability kind, built by walking the existing capability accounting
     * table. Read-only copy mapped into the same readers as inspect. See
     * platform/include/platform/authority.h for what this is and,
     * importantly, what it is not -- this is not a reading of kernel state,
     * seL4 offers no capability-enumeration syscall.
     */
    if (inspect_cc_vspace != seL4_CapNull) {
        seL4_CPtr frame = seL4_CapNull;
        if (ut_alloc_cap(seL4_ARM_SmallPageObject, 0u, &frame) != seL4_NoError ||
            pd_vspace_map_device_frame(seL4_CapInitThreadVSpace, frame,
                                      RT_VQ_SCRATCH_VA) != seL4_NoError) {
            dbg_puts("[rt] authority mapping failed; refusing partial boot\n");
            return;
        }
        seL4_CPtr readers[] = {inspect_cc_vspace, inspect_operator_vspace};
        for (unsigned i = 0; i < 2; i++) {
            if (!readers[i]) continue;
            seL4_CPtr reader = ut_alloc_slot();
            if (!reader || seL4_CNode_Copy(seL4_CapInitThreadCNode, reader, 64u,
                    seL4_CapInitThreadCNode, frame, 64u,
                    seL4_CapRights_new(0, 0, 1, 0)) != seL4_NoError ||
                pd_vspace_map_device_frame(readers[i], reader, AOS_AUTHORITY_BOOT_VA) != seL4_NoError) {
                dbg_puts("[rt] authority reader mapping failed; refusing partial boot\n");
                return;
            }
        }
        _Static_assert(sizeof(aos_authority_snapshot_t) <= 4096, "authority fits one page");
        aos_authority_snapshot_t *snap = (aos_authority_snapshot_t *)RT_VQ_SCRATCH_VA;
        aos_authority_init(snap);
        uint32_t acct_total = cap_acct_count();
        for (uint32_t ai = 0; ai < acct_total; ai++) {
            const cap_acct_entry_t *e = cap_acct_get(ai);
            if (!e) continue;
            (void)aos_authority_add(snap, e->pd_index, e->name,
                                    aos_authority_kind_from_sel4(e->obj_type));
        }
        if (aos_authority_validate(snap) != AOS_AUTHORITY_OK) {
            dbg_puts("[rt] authority snapshot invalid; refusing partial boot\n");
            return;
        }
        if (seL4_ARCH_Page_Unmap(frame) != seL4_NoError) return;
    }

    /* ── Step 4.5: Capability audit baseline ─────────────────────────────── */
    /*
     * After all PDs are started, record the initial capability counts per PD
     * as a regression baseline.  cap_tree_verify_all_pds() is implemented in
     * cap_audit.c; it walks the cap accounting table and logs counts.
     *
     * The OP_CAP_AUDIT and OP_CAP_AUDIT_GUEST handlers are available to the
     * controller PD via the root task's service endpoint.  They are dispatched
     * from the server loop (to be wired in via sel4_server_register once the
     * server loop is introduced in a future sprint).
     *
     * For now, declare the handlers here so the linker confirms they resolve:
     */
    (void)handle_cap_audit;
    (void)handle_cap_audit_guest;

    cap_tree_verify_all_pds();

#if defined(AGENTOS_SEL4_TEST_IMAGE) && defined(__aarch64__)
    /* agentos-8f5: on aarch64 the contract-runner PD (test_runner.elf) emits the
     * authoritative TAP stream + TAP_DONE sentinel once the service PDs are in
     * their server loops.  The root task must NOT emit TAP_DONE here — doing so
     * makes run-tests tear down QEMU before any PD (incl. the runner) executes. */
    dbg_puts("[rt] test image: contract-runner PD will emit TAP after PD bringup\n");
#elif defined(AGENTOS_SEL4_TEST_IMAGE)
    /* Other arches (e.g. x86_64 reduced smoke) have no contract-runner PD wired
     * yet, so the root task emits the boot-proof TAP itself. */
    dbg_puts("TAP version 14\n");
    dbg_puts("ok 1 - root task booted current board topology\n");
    dbg_puts("1..1\n");
    dbg_puts("TAP_DONE:0\n");
#endif

#ifdef AGENTOS_PC99_IPC
    if (!pc99_signature_verified || !report || started != PC99_DOMAIN_COUNT ||
        started != sys->pd_count) return;
#ifdef AGENTOS_PC99_SURVIVE
#ifdef AGENTOS_PC99_RECYCLE
    if (!cycle.generation && !pc99_ready(&survivor)) {
#else
    if (!pc99_ready(&survivor)) {
#endif
        dbg_puts("[rt] PC99 service report rejected: sentinel\n");
        return;
    }
#ifdef AGENTOS_PC99_RECYCLE
    dbg_puts("[rt] PC99 generation=");
    dbg_hex(cycle.generation);
    dbg_puts("\n");
#else
    dbg_puts("[rt] PC99 survivor page ready\n");
#endif
#endif
    dbg_puts("[rt] awaiting PC99 service report\n");
    seL4_Word sender = 0;
#ifdef AGENTOS_PC99_REVOKE
#ifdef AGENTOS_PC99_RECYCLE
    seL4_CPtr ack = cycle.ack;
    const seL4_Word expected = PC99_GENERATION_BADGE(cycle.generation);
#else
    const seL4_Word expected = PC99_REPORT_BADGE;
    seL4_CPtr ack;
    if (ut_alloc_cap(seL4_ReplyObject, 0u, &ack) != seL4_NoError) return;
#endif
    unsigned depth = sys->pds[PC99_CLIENT_INDEX].cnode_size_bits;
    seL4_MessageInfo_t result = seL4_Recv(report, &sender, ack);
    if (sender != expected || seL4_MessageInfo_get_label(result) != PC99_REPORT_LABEL ||
        seL4_MessageInfo_get_length(result) != 1 || seL4_MessageInfo_get_extraCaps(result) ||
        seL4_GetMR(0) != PC99_ROUNDS ||
        seL4_CNode_Delete(client_cnode, PD_CNODE_SLOT_ENTROPY_PD_EP, depth) != seL4_NoError) {
        dbg_puts("[rt] PC99 service report rejected\n");
        return;
    }
    seL4_Send(ack, seL4_MessageInfo_new(0, 0, 0, 0));
    result = seL4_Wait(report, &sender);
    if (sender != expected || seL4_MessageInfo_get_label(result) != PC99_RETRY_LABEL ||
        seL4_MessageInfo_get_length(result) != 1 || seL4_MessageInfo_get_extraCaps(result) ||
        seL4_GetMR(0) != 1) {
        dbg_puts("[rt] PC99 service report rejected: retry\n");
        return;
    }
    dbg_puts("[rt] PC99 deleted slot retry reported InvalidCapability\n");
#ifdef AGENTOS_PC99_RECYCLE
    dbg_puts("[rt] PC99 retry badge=");
    dbg_hex(sender);
    dbg_puts("\n");
#elif defined(AGENTOS_PC99_SURVIVE)
    if (!pc99_progress(&survivor)) {
        dbg_puts("[rt] PC99 service report rejected: pressure\n");
        return;
    }
#endif
    result = seL4_Wait(g_fault_ep, &sender);
    /* x86 page fault bits P=0, W=1, U=1, RSVD=0, I/D=0. */
    if (sender != PC99_FAULT_BADGE || seL4_MessageInfo_get_label(result) != seL4_Fault_VMFault ||
        seL4_MessageInfo_get_length(result) != seL4_VMFault_Length ||
        seL4_MessageInfo_get_extraCaps(result) ||
        seL4_GetMR(seL4_VMFault_Addr) != PC99_FAULT_ADDRESS ||
        seL4_GetMR(seL4_VMFault_PrefetchFault) || (seL4_GetMR(seL4_VMFault_FSR) & 31u) != 6u ||
        seL4_TCB_Suspend(reporter) != seL4_NoError ||
        seL4_CNode_Delete(client_cnode, PC99_REPORT_SLOT, depth) != seL4_NoError) {
        dbg_puts("[rt] PC99 service report rejected: fault\n");
        return;
    }
    dbg_puts("[rt] PC99 unmapped user write denied\n");
#ifdef AGENTOS_PC99_RECYCLE
    if (!pc99_recycle(&cycle, &survivor, report, sys->pds[PC99_SURVIVOR_INDEX].priority)) {
        dbg_puts("[rt] PC99 service report rejected: recycle\n");
        return;
    }
    } /* signed PC99 generations */
#elif defined(AGENTOS_PC99_SURVIVE)
    if (!pc99_challenge(&survivor)) {
        dbg_puts("[rt] PC99 service report rejected: survivor\n");
        return;
    }
    dbg_puts("[rt] PC99 survivor calls=32 page intact suspended slots removed unmapped\n");
#endif
#else
    seL4_MessageInfo_t result = seL4_Wait(report, &sender);
    seL4_Word rounds = seL4_GetMR(0);
    unsigned depth = sys->pds[PC99_CLIENT_INDEX].cnode_size_bits;
    if (seL4_TCB_Suspend(reporter) != seL4_NoError ||
        seL4_CNode_Delete(client_cnode, PD_CNODE_SLOT_ENTROPY_PD_EP, depth) != seL4_NoError ||
        seL4_CNode_Delete(client_cnode, PC99_REPORT_SLOT, depth) != seL4_NoError ||
        sender != PC99_REPORT_BADGE ||
        seL4_MessageInfo_get_label(result) != PC99_REPORT_LABEL ||
        seL4_MessageInfo_get_length(result) != 1 || seL4_MessageInfo_get_extraCaps(result) ||
        rounds != PC99_ROUNDS) {
        dbg_puts("[rt] PC99 service report rejected\n");
        return;
    }
#endif
    dbg_puts("[rt] PC99 IPC unavailable=32 version=32 range=64 client suspended endpoints removed\n");
#endif
    dbg_puts("[rt] boot complete — yielding to PDs\n");

#if defined(__x86_64__) && defined(AGENTOS_X86_VTX)
    /*
     * The VMM uses its private report endpoint for the exact exit observed
     * after VM entry. Never receive on its lifecycle service endpoint.
     * Validate the complete small protocol before emitting the
     * qualification marker, then resume normal root fault handling.
     */
#if defined(AGENTOS_X86_FIRMWARE_RESET) && defined(AGENTOS_X86_SECONDARY_BLOCK)
    if (!g_x86_blk_ready) return;
    seL4_Word ready_badge = 0;
    seL4_Wait(g_x86_blk_ready, &ready_badge);
    if (ready_badge != AOS_BLK_READY_BADGE) return;
    dbg_puts("[rt] two PCI media initialized by block driver\n");
#endif
    if (g_x86_vtx_proof_endpoint == seL4_CapNull) {
        dbg_puts("[rt] x86 VMX EPT proof FAILED: endpoint unavailable\n");
        return;
    }
    {
        seL4_Word badge = 0u;
        seL4_MessageInfo_t tag =
            seL4_Wait(g_x86_vtx_proof_endpoint, &badge);
#ifdef AGENTOS_X86_DUAL_GUEST
        dbg_puts("[rt] x86 coordinator report service=");
        dbg_hex(badge);
        dbg_puts("\n");
#endif
#ifdef AGENTOS_X86_USERSPACE_PROOF
        unsigned lifecycle_traces = 0u;
        while (badge == 0u && seL4_MessageInfo_get_label(tag) == AOS_X86_LIFECYCLE_TRACE_LABEL &&
               seL4_MessageInfo_get_length(tag) == 4u && lifecycle_traces++ < 33u) {
            seL4_Word trace[4];
            for (unsigned i = 0; i < 4u; i++) trace[i] = seL4_GetMR(i);
            dbg_puts("[rt] x86 lifecycle opcode="); dbg_hex(trace[0]);
            dbg_puts(" status="); dbg_hex(trace[1]);
            dbg_puts(" state="); dbg_hex(trace[2]);
            dbg_puts(" started="); dbg_hex(trace[3]); dbg_puts("\n");
            tag = seL4_Wait(g_x86_vtx_proof_endpoint, &badge);
        }
#endif
        seL4_Word status = seL4_GetMR(0);
        seL4_Word reason = seL4_GetMR(1);
        seL4_Word rip = seL4_GetMR(2);
        seL4_Word instruction_len = seL4_GetMR(3);
#if defined(AGENTOS_X86_USERSPACE_PROOF) || defined(AGENTOS_X86_DUAL_GUEST)
        if (badge == AOS_X86_LIFECYCLE_FAULT_BADGE ||
            (badge & AOS_X86_DUAL_FAULT_BADGE)) {
            dbg_puts("[rt] x86 native VMM fault label=");
            dbg_hex(seL4_MessageInfo_get_label(tag));
            dbg_puts(" words="); dbg_hex(seL4_MessageInfo_get_length(tag));
            dbg_puts(" mr0="); dbg_hex(status);
            dbg_puts(" mr1="); dbg_hex(reason);
            dbg_puts(" mr2="); dbg_hex(rip);
            dbg_puts(" mr3="); dbg_hex(instruction_len); dbg_puts("\n");
        }
#endif
#ifdef AGENTOS_X86_FIRMWARE_RESET
        if (seL4_MessageInfo_get_label(tag) == AOS_X86_VTX_PROOF_LABEL &&
            seL4_MessageInfo_get_length(tag) == AOS_X86_FIRMWARE_REPORT_WORDS) {
            seL4_Word counters[6];
            for (unsigned i=0; i<6; i++) counters[i]=seL4_GetMR(4+i);
            seL4_Word snapshot[AOS_X86_FIRMWARE_SNAPSHOT_WORDS];
            for (unsigned i=0; i<AOS_X86_FIRMWARE_SNAPSHOT_WORDS; i++)
                snapshot[i]=seL4_GetMR(10+i);
            seL4_Word chain[AOS_X86_FIRMWARE_CHAIN_WORDS];
            for (unsigned i=0; i<AOS_X86_FIRMWARE_CHAIN_WORDS; i++)
                chain[i]=seL4_GetMR(10+AOS_X86_FIRMWARE_SNAPSHOT_WORDS+i);
            seL4_Word boot[4];
            for (unsigned i=0; i<4; i++) boot[i]=seL4_GetMR(116+i);
            dbg_puts("[rt] firmware timer exits="); dbg_hex(counters[0]);
            dbg_puts(" injections="); dbg_hex(counters[1]);
            dbg_puts(" eois="); dbg_hex(counters[2]);
            dbg_puts(" rate_shift="); dbg_hex(counters[3]);
            dbg_puts(" tsc_hz="); dbg_hex(counters[4]);
            dbg_puts(" halt_exits="); dbg_hex(counters[5]); dbg_puts("\n");
            dbg_puts("[rt] firmware boot bytes kernel="); dbg_hex(boot[0]);
            dbg_puts(" initrd="); dbg_hex(boot[1]);
            dbg_puts(" cmdline="); dbg_hex(boot[2]);
            dbg_puts(" last_qualification="); dbg_hex(boot[3]); dbg_puts("\n");
            if (status == AOS_X86_VTX_PROOF_FAIL && reason == 0x425544u) {
              for (unsigned set=0; set<2; set++) {
                const seL4_Word *view=snapshot+set*AOS_X86_FIRMWARE_SNAPSHOT_SET_WORDS;
                dbg_puts(set ? "[rt] firmware last HLT or PM poll exit\n" :
                               "[rt] firmware budget exit\n");
                for (unsigned region=0; region<2; region++) {
                    unsigned count=region ? AOS_X86_FIRMWARE_STACK_WORDS :
                                            AOS_X86_FIRMWARE_CODE_WORDS;
                    unsigned start=4+(region ? AOS_X86_FIRMWARE_CODE_WORDS : 0);
                    dbg_puts(region ? "[rt] firmware stack snapshot\n" :
                                      "[rt] firmware code snapshot\n");
                    for (unsigned i=0; i<count; i++) {
                        if (!(view[2+region] & (UINT64_C(1) << i))) break;
                        dbg_puts("[rt] snapshot "); dbg_hex(view[region]+8u*i);
                        dbg_puts(" = "); dbg_hex(view[start+i]); dbg_puts("\n");
                    }
                }
              }
              seL4_Word frame=chain[0];
              for (unsigned i=0; i<AOS_X86_FIRMWARE_CHAIN_FRAMES && i<chain[1]; i++) {
                  dbg_puts("[rt] firmware observed frame "); dbg_hex(frame);
                  dbg_puts(" return "); dbg_hex(chain[3+2*i]);
                  dbg_puts(" next "); dbg_hex(chain[2+2*i]); dbg_puts("\n");
                  frame=chain[2+2*i];
              }
            }
        }
#endif
        if (badge == 0u && seL4_MessageInfo_get_label(tag) == AOS_X86_VTX_PROOF_LABEL &&
#ifdef AGENTOS_X86_FIRMWARE_RESET
            seL4_MessageInfo_get_length(tag) == AOS_X86_FIRMWARE_REPORT_WORDS &&
#else
            seL4_MessageInfo_get_length(tag) == 4u &&
#endif
#ifdef AGENTOS_X86_FIRMWARE_RESET
#ifdef AGENTOS_X86_USERSPACE_PROOF
            status == AOS_X86_VTX_LIFECYCLE_PASS && reason == 10u &&
            instruction_len == 3u && rip < 0x0000800000000000ull) {
            dbg_puts("[rt] x86 Linux ring3 initramfs syscall proof verified\n");
            dbg_puts("[rt] x86 canonical host network attachment verified\n");
            dbg_puts("[rt] x86 host block queue read verified\n");
            dbg_puts("[rt] x86 Linux guest block read verified\n");
            dbg_puts("[rt] x86 Linux guest network packet roundtrip verified\n");
            dbg_puts("[rt] x86 terminal teardown and zeroed pool reuse verified\n");
            dbg_puts("[rt] x86 lifecycle client suspend resume destroy verified\n");
#else
            status == AOS_X86_VTX_FIRMWARE_CONFIG &&
            reason == 30u && rip <= 0xffffffffu &&
            (instruction_len >> 16) == 0x511u && (instruction_len & (1u << 4))) {
            dbg_puts("[rt] x86 OVMF PCI configuration and fw_cfg string exit verified\n");
            dbg_puts("[rt] x86 canonical host network attachment verified\n");
            dbg_puts("[rt] x86 host block queue read verified\n");
            dbg_puts("[rt] firmware exit reason="); dbg_hex(reason);
            dbg_puts(" linear RIP="); dbg_hex(rip);
            dbg_puts(" qualification="); dbg_hex(instruction_len); dbg_puts("\n");
#endif
#else
#ifdef AGENTOS_X86_GUEST_FAULT_PROOF
            status == AOS_X86_VTX_GUEST_FAULTS_PASS &&
#elif defined(AGENTOS_X86_FIRMWARE_MODES)
            status == AOS_X86_VTX_MODES_PASS &&
#else
            status == AOS_X86_VTX_PROOF_PASS &&
#endif
            (reason & 0xffffu) == AOS_X86_VTX_HLT_EXIT_REASON &&
            rip == AOS_X86_VTX_GUEST_RIP &&
            instruction_len == AOS_X86_VTX_HLT_INSTRUCTION_LEN) {
#ifdef AGENTOS_X86_GUEST_FAULT_PROOF
            dbg_puts("[rt] x86 guest GP read/write handlers and IRET recovery verified\n");
#elif defined(AGENTOS_X86_FIRMWARE_MODES)
            dbg_puts("[rt] x86 VMX real protected long entry modes verified\n");
#else
            dbg_puts("[rt] x86 VMX EPT HLT exit verified\n");
#endif
#endif
#if defined(AGENTOS_X86_FIRMWARE_RESET) && !defined(AGENTOS_X86_USERSPACE_PROOF)
        } else if (badge == 0u && seL4_MessageInfo_get_label(tag) == AOS_X86_VTX_PROOF_LABEL &&
                   seL4_MessageInfo_get_length(tag) == AOS_X86_FIRMWARE_REPORT_WORDS &&
                   status == AOS_X86_VTX_PCI_S5 && reason == 30u &&
                   (instruction_len & ~(seL4_Word)3u) == 0x2000u) {
            dbg_puts("[rt] x86 PCI guest entered ACPI S5\n");
#endif
        } else {
            dbg_puts("[rt] x86 VMX EPT proof FAILED status=");
            dbg_hex(status);
            dbg_puts(" reason=");
            dbg_hex(reason);
            dbg_puts(" rip=");
            dbg_hex(rip);
            dbg_puts(" len=");
            dbg_hex(instruction_len);
            dbg_puts("\n");
            return;
        }
    }
#endif

    /* ── Step 5: Yield CPU to PDs via IPC block ───────────────────────────── */
    /*
     * Blocking on seL4_Wait is sufficient to yield CPU — the root task enters
     * IPC-waiting state and the scheduler picks the next runnable PD.
     * Do NOT lower priority before blocking: SetPriority on self causes
     * immediate preemption in seL4 MCS (if higher-priority threads are ready),
     * meaning the root task loses CPU before it can reach seL4_Wait, and may
     * not regain it if its SC budget was consumed during init.
     */
#ifdef ROOT_FAULT_PROBE
    /* Hoisted above the child-spawn installer below so that root can report
     * the install over the serial contract: the PL011 was handed to
     * serial_pd long ago, so dbg_puts is a no-op by this point. */
    serial_log_t probe_log = {0};
    seL4_CPtr probe_serial_frame = ut_alloc_slot();
    if (probe_serial_frame != seL4_CapNull &&
        seL4_CNode_Copy(seL4_CapInitThreadCNode, probe_serial_frame, 64u,
                       seL4_CapInitThreadCNode, g_serial_shmem_frame_cap,
                       64u, seL4_AllRights) == seL4_NoError &&
        pd_vspace_map_device_frame(seL4_CapInitThreadVSpace,
                                  probe_serial_frame, AGENTOS_SERIAL_SHMEM_VA) == seL4_NoError) {
        probe_log.ep = ep_alloc_for_service(SVC_ID_SERIAL);
    }
#endif

#ifdef AGENTOS_CHILD_SPAWN_TEST
    /*
     * Serve exactly ONE child-spawn fault-handler install request, then
     * fall through to the ordinary fault loop below.
     *
     * child_spawn_parent calls here with its freshly created child's TCB
     * capability, after writing the child's initial registers and BEFORE
     * creating the child's SchedContext. Root installs its own badged
     * fault-handler capability on that TCB. Because the child has no
     * SchedContext yet, the null SchedContext argument below is a no-op
     * rather than an unbind (decodeSetSchedParams compares the requested
     * SC against the one already bound); the parent binds the real one
     * afterwards with seL4_SchedContext_Bind, which does not touch the
     * fault handler.
     *
     * Single-shot on purpose. Only the terminal fault probe asks for a
     * handler. The reclamation cycles and failed mint pass seL4_CapNull.
     * If the parent never gets that far, root simply stays blocked here
     * and no probe marker is printed, which is the correct outcome: the
     * parent's own FAIL marker is what the test then reports.
     *
     * What this does and does not establish. It removes the parent from
     * the trust path for the MESSAGE: no PD holds a capability to
     * g_fault_ep or any derivative, so AOS_CHILD_SPAWN_PROBE_BADGE can
     * only reach the loop below via a kernel-generated fault IPC. It does
     * not remove the parent from the trust path for WHICH THREAD: root
     * cannot tell one of the parent's threads from another, so a PD in
     * this position could present a thread of its own and have it take a
     * genuine fault at the configured address in the required direction. The marker
     * therefore means "a thread this PD created really faulted, as
     * reported by the kernel, at exactly that address in exactly that
     * direction" -- not "the message was composed by the kernel" (which
     * was all it meant before) and not "the faulting thread was the
     * child" (which root has no way to check).
     */
    /* The native network probe faults the already badged parent itself.
     * It never asks root to install a handler on a child. */
    if (ROOT_PROBE_NATIVE != 1 && g_child_spawn_install_ep != seL4_CapNull &&
        g_child_spawn_install_reply != seL4_CapNull &&
        g_child_spawn_install_recv != seL4_CapNull &&
        g_child_spawn_fault_ep != seL4_CapNull) {
        seL4_SetCapReceivePath(seL4_CapInitThreadCNode,
                               g_child_spawn_install_recv, 64u);
        seL4_Word install_badge = 0u;
        seL4_MessageInfo_t install_tag = seL4_Recv(g_child_spawn_install_ep,
                                                   &install_badge,
                                                   g_child_spawn_install_reply);
        seL4_Word install_status = 1u;
        if (install_badge == AOS_CHILD_SPAWN_INSTALL_BADGE &&
            seL4_MessageInfo_get_label(install_tag) == AOS_CHILD_SPAWN_INSTALL_LABEL &&
            seL4_MessageInfo_get_extraCaps(install_tag) == 1u &&
            seL4_MessageInfo_get_capsUnwrapped(install_tag) == 0u &&
            seL4_TCB_SetSchedParams(g_child_spawn_install_recv,
                                     seL4_CapInitThreadTCB,
                                     255u,
                                     (seL4_Word)AOS_CHILD_SPAWN_CHILD_PRIORITY,
                                     seL4_CapNull,
                                     g_child_spawn_fault_ep) == seL4_NoError) {
            install_status = 0u;
        }
        /* Root keeps no capability to the child's TCB: it was needed for
         * exactly one invocation. */
        (void)seL4_CNode_Delete(seL4_CapInitThreadCNode,
                                g_child_spawn_install_recv, 64u);
        seL4_SetCapReceivePath(seL4_CapInitThreadCNode, seL4_CapNull, 0u);
#ifdef AGENTOS_CHILD_SHORT
        /* Direct UART access ends before the parent is configured. Report
         * through the existing service after the last timed generation. */
        if (short_serial_count == 1u)
            serial_log_puts(&probe_log, "[rt] short serial SC configured\n");
        if (short_parent_count == 1u)
            serial_log_puts(&probe_log, "[rt] short parent SC configured\n");
#elif defined(AGENTOS_TRACE_BATCH)
        if (bound_parent == 1 && bound_serial == 1 && bound_collector == 1) {
#ifdef AGENTOS_CHILD_REUSE_SC
            if (retained_children == 1 && AOS_CHILD_REUSE_BUDGET_US == 10000u &&
                AOS_CHILD_REUSE_PERIOD_US == 1000000u)
                serial_log_puts(&probe_log, "[rt] retained child SC 10000/1000000 us without SchedControl\n");
#endif
            serial_log_puts(&probe_log, AOS_CHILD_REFILL_BOUND);
            serial_log_puts(&probe_log, AOS_CHILD_SCHEDULE_BOUND);
        }
#else
        if (normal_serial_count == 1u && normal_parent_count == 1u)
            serial_log_puts(&probe_log, AOS_CHILD_NORMAL_BOUND);
#endif
        serial_log_puts(&probe_log, install_status == 0u ?
            AOS_CHILD_SPAWN_MARKER_ROOT_FAULT_EP_INSTALLED :
            "[rt] child-spawn: fault-handler install REFUSED\n");
        seL4_Send(g_child_spawn_install_reply,
                  /* Masked for the same reason as child_spawn.c's request:
                   * a non-constant label keeps seL4_MessageInfo_new's
                   * range assert alive at link time. */
                  seL4_MessageInfo_new(install_status & 0xfffffffffffffull,
                                       0u, 0u, 0u));
    }
#endif

    if (g_fault_ep != seL4_CapNull) {
#ifdef AGENTOS_PC99_MARKER
        if (pc99_signature_verified && started == AOS_PC99_MARKER_COUNT && sys->pd_count == started && pc99_mark(bi))
            dbg_puts("[rt] display marker written\n");
        else
            dbg_puts("[rt] display marker unavailable\n");
#endif
        dbg_puts("[rt] parking on fault_ep\n");
        for (;;) {
            seL4_Word badge = 0u;
            seL4_MessageInfo_t tag = seL4_Wait(g_fault_ep, &badge);
            seL4_Word label = seL4_MessageInfo_get_label(tag);
#ifdef ROOT_FAULT_PROBE
            if (badge == ROOT_PROBE_BADGE && label == seL4_Fault_VMFault &&
                seL4_MessageInfo_get_length(tag) >= seL4_VMFault_Length &&
                seL4_GetMR(seL4_VMFault_Addr) == ROOT_PROBE_ADDRESS &&
                seL4_GetMR(seL4_VMFault_PrefetchFault) == 0u &&
                ((seL4_GetMR(seL4_VMFault_FSR) >> 6u) & 1u) == ROOT_PROBE_WRITE) {
                serial_log_puts(&probe_log, ROOT_PROBE_MESSAGE);
            }
#endif
            dbg_puts("[rt] FAULT label=");
            dbg_hex(label);
            dbg_puts(" badge=");
            dbg_hex(badge);
            dbg_puts("\n    MR0-7(regs):");
            for (int mri = 0; mri <= 7; mri++) {
                dbg_puts(" ");
                dbg_hex(seL4_GetMR(mri));
            }
            dbg_puts("\n    MR8(IP)=");
            dbg_hex(seL4_GetMR(8));
            dbg_puts(" MR9=");
            dbg_hex(seL4_GetMR(9));
            dbg_puts(" MR10=");
            dbg_hex(seL4_GetMR(10));
            dbg_puts(" MR11=");
            dbg_hex(seL4_GetMR(11));
            dbg_puts("\n");
        }
    }

    /* Fallback if fault endpoint unavailable — spin with yield */
    dbg_puts("[rt] WARNING: fault_ep unavail, spinning\n");
    for (;;) {
        seL4_Yield();
    }
}

/* ── Root task entry point ────────────────────────────────────────────────── */

/*
 * _rt_start — seL4 root task C entry point.
 *
 * On AArch64, called from start_aarch64.S after SP is initialized.
 * On RISC-V, called from start_riscv64.S after SP is initialized.
 * On x86_64, start_x86_64.S installs a bootstrap stack before calling C.
 *
 * seL4 AArch64 boot protocol: BootInfo pointer is in x0 (capRegister).
 * seL4 RISC-V boot protocol:  BootInfo pointer is in a0.
 * seL4 x86_64 boot protocol:  BootInfo pointer is in rdi.
 */
#if defined(__aarch64__) || defined(__riscv)
/*
 * _rt_start — AArch64 C entry from start_aarch64.S, RISC-V C entry from
 * start_riscv64.S.
 *
 * seL4 AArch64 boot protocol: capRegister (x0) = bi_frame_vptr (BootInfo
 * virtual address in root task's VSpace).  start_aarch64.S preserves x0
 * (only touches x9 and sp) before branching here, so the C calling
 * convention delivers seL4's x0 as bi.  RISC-V is the same arrangement with
 * a0 in place of x0: start_riscv64.S touches only t0 and sp.
 */
void __attribute__((noreturn)) _rt_start(seL4_BootInfo *bi)
{
    /*
     * seL4 computes bi_frame_vptr = ui_v_reg_end + PAGE_SIZE without rounding
     * up first, so bi_frame_vptr may not be page-aligned (e.g. 0x6889c268).
     * The BootInfo frame is always mapped at floor(bi_frame_vptr, PAGE_SIZE)
     * and the struct is written at offset 0 within that frame.  Align down so
     * we read the struct from its true base.
     */
    bi = (seL4_BootInfo *)((seL4_Word)bi & ~(seL4_Word)0xFFF);
    dbg_puts("[rt] bi=");
    dbg_hex((seL4_Word)bi);
    dbg_puts("\n");
    root_task_main(bi);
    __builtin_unreachable();
}
#elif defined(__x86_64__)
void __attribute__((noreturn)) _rt_start_x86_64(seL4_BootInfo *bi)
{
    root_task_main(bi);
#ifdef AGENTOS_PC99_ADMIT
    pc99_park();
#endif
    __builtin_unreachable();
}
#else
void __attribute__((noreturn)) _start(seL4_BootInfo *bi)
{
#if !defined(__riscv) && !defined(__x86_64__)
    bi = (seL4_BootInfo *)0;
#endif
    root_task_main(bi);
    __builtin_unreachable();
}
#endif
