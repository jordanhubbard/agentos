/*
 * child_spawn_contract.h — slot/VA layout for the child-spawn demonstration
 * pair (test image only).
 *
 * Built only when AGENTOS_CHILD_SPAWN_TEST is defined (see
 * kernel/agentos-root-task/Makefile and system_desc_aarch64.c); absent
 * from the default PD set and from every other focused test-image variant
 * (AGENTOS_SEL4_TEST_IMAGE / AGENTOS_NATIVE_RUST_TEST /
 * AGENTOS_FRAMEBUFFER_TEST / AGENTOS_CAP_LEND_TEST), same mutual-exclusion
 * discipline the Makefile already enforces for those.
 *
 * ONE PD, child_spawn_parent, exercises libs/pd-support/child_spawn.c
 * end-to-end: at run time it creates a SECOND domain (not a system_desc
 * row -- see child_spawn.h's file header on why the child's code is
 * instead linked as a raw binary blob into the parent's own ELF), endows
 * it from its own authority, starts it, and observes what it does with
 * what it was given. The four probes T6 Task 3 asserts on target are:
 *
 *   Probe 1 -- the child USES its endowment. It reads an exact 16-byte
 *     pattern the parent wrote into an endowed frame, invokes the endowed
 *     FRAME CAPABILITY itself (seL4_ARM_Page_GetAddress, which needs the
 *     capability, not just the mapping), writes a response back through
 *     the mapping, and only then signals the parent through the endowed
 *     Signal-only Notification derivative. The parent re-maps its own
 *     capability to that same frame and checks the response byte for
 *     byte, including that the physical address the CHILD reported
 *     matches the one the PARENT sees -- proof the child held a
 *     capability to that exact frame, not merely a window onto memory.
 *
 *   Probe 2 -- the child cannot EXCEED its endowment. Its last act is a
 *     read at AOS_CHILD_SPAWN_WITHHELD_VA, a page the parent deliberately
 *     never mapped and never endowed. The child faults, and the ROOT TASK
 *     -- not the parent, not the child -- verifies the exact badge,
 *     address and direction through its own fault-probe oracle (main.c's
 *     ROOT_PROBE_* block). A timeout or an unrelated fault cannot satisfy
 *     it. The badged fault endpoint the oracle keys on is installed on
 *     the child's TCB by ROOT, from root's own CSpace (see
 *     AOS_CHILD_SPAWN_INSTALL_EP_SLOT below): the parent holds no
 *     capability to root's fault endpoint at all, so the marker cannot
 *     be produced by any message a PD composes -- only by a real kernel
 *     fault.
 *
 *   Probe 3 -- a failed endowment leaves nothing running. The parent
 *     performs a FIRST, deliberately doomed spawn whose endowment names
 *     AOS_CHILD_SPAWN_ABSENT_SLOT, a slot in the parent's own CNode that
 *     is permanently empty. Task 1's validator passes it (the descriptor
 *     is internally consistent -- the parent's holdings declaration is a
 *     claim, not a measurement), the first mint succeeds, and the second
 *     fails in the kernel. aos_child_spawn() then destroys the child's
 *     CNode, taking the already-successful mint with it, and never
 *     resumes the TCB. The parent asserts the error, that the staging
 *     range was fully torn down, that no signal ever arrived, and that
 *     the ledger below is still empty.
 *
 *   Probe 4 -- the ledger reports the child. aos_child_spawn() appends to
 *     an endowment-delta ledger (platform/endow_ledger.h) on each
 *     successful mint; the parent merges it into a T4 authority snapshot
 *     and prints it. This is a REPORT, not a proof -- see
 *     platform/endow_ledger.h.
 *
 * Slot numbers below start at 44, clear of every PD_CNODE_SLOT_* constant
 * system_desc.h defines (system_desc.h's own values go up to 47, but each
 * is only ever populated by root for a PD of the matching role --
 * net_virt, input_virt, entropy_pd, etc. -- never for child_spawn_parent,
 * so reusing the number range is safe). The scratch range
 * (AOS_CHILD_SPAWN_SCRATCH_BASE..+COUNT) extends past
 * PD_IRQHANDLER_SLOT_BASE (64), which is likewise safe: that base only
 * matters for a PD with irq_count > 0, and child_spawn_parent has none.
 */
#pragma once

#include <platform/authority.h> /* aos_authority_kind_t -- see the KIND_*
                                 * constants near the bottom of this file. */

/* ── Boot-time grants to child_spawn_parent (main.c's
 * AGENTOS_CHILD_SPAWN_TEST provisioning block) ─────────────────────────── */

/* Self-reference to the parent's own CNode, same pattern as
 * AOS_CAP_LEND_SELF_CNODE_SLOT / AOS_GUEST_RAM_SELF_CNODE elsewhere. */
#define AOS_CHILD_SPAWN_SELF_CNODE_SLOT      44u

/* Self-reference to the parent's own TCB -- this PD's own mcp is 255 (set
 * by root at boot, same as every PD -- see pd_tcb.c), so the parent can
 * use this as the SetSchedParams/SetPriority authority when creating its
 * child's TCB, exactly as root uses seL4_CapInitThreadTCB for every PD. */
#define AOS_CHILD_SPAWN_SELF_TCB_SLOT         45u

/* Untyped pool the parent retypes the child's CNode/VSpace/page tables/
 * frames/TCB/SchedContext from, AND the notification object and the two
 * frames the parent creates for itself before calling aos_child_spawn().
 * Nothing the parent retypes at run time comes from anywhere else. */
#define AOS_CHILD_SPAWN_POOL_SLOT             46u

/* Size, in bits, of the untyped pool granted at AOS_CHILD_SPAWN_POOL_SLOT.
 * 1 MiB: generous headroom over the TWO spawns this demo performs (the
 * deliberately failed one for Probe 3 and the successful one for Probes
 * 1/2/4), each consuming one CNode, one VSpace, up to ~12 page-table
 * objects across four mappings, two leaf frames, one TCB and one
 * SchedContext -- plus the parent's own notification and two frames.
 * seL4_Untyped_Retype is a bump allocator with no free, so the failed
 * spawn's objects are NOT returned to the pool (see child_spawn.h's
 * "Untyped exhaustion"); the headroom here is what makes a second spawn
 * after a failed one possible at all. Review Focus item 3 (exhaustion
 * mid-creation) is about HANDLING running out, not about this demo
 * actually hitting the limit. */
#define AOS_CHILD_SPAWN_POOL_BITS             20u

/* ASID-pool slice for assigning the child's freshly retyped VSpace an
 * ASID -- not Untyped-derived, so not part of the pool above (same
 * reasoning as AOS_GUEST_ASID_POOL_CAP for the guest-RAM VMM). */
#define AOS_CHILD_SPAWN_ASID_POOL_SLOT        47u

/* SchedControl capability (this core) for configuring the child's
 * SchedContext -- MCS kernels only, not Untyped-derived. */
#define AOS_CHILD_SPAWN_SCHEDCONTROL_SLOT     48u

/* Slot, in the PARENT's own CNode, where the parent retypes the
 * Notification object it endows a Signal-only derivative of into the
 * child. */
#define AOS_CHILD_SPAWN_PARENT_NTFN_SLOT      49u

/* Self-reference to the parent's own VSpace -- used ONLY by
 * child_spawn_parent.c itself (not by aos_child_spawn(), which never
 * touches the parent's own address space) to temporarily map a freshly
 * retyped frame into its OWN VSpace long enough to write the child's
 * image bytes (or the Probe 1 pattern) in, before handing that frame to
 * aos_child_spawn() to map into the CHILD's VSpace. Same self-reference
 * pattern as AOS_CAP_LEND_SELF_VSPACE_SLOT. */
#define AOS_CHILD_SPAWN_SELF_VSPACE_SLOT      50u

/* Slot, in the parent's own CNode, for the content frame the parent
 * retypes from its pool and populates before calling aos_child_spawn().
 * Outside the scratch range: this object's lifetime is the parent's
 * choice, not aos_child_spawn()'s -- the library only maps it, never
 * retypes or deletes it. */
#define AOS_CHILD_SPAWN_CONTENT_FRAME_SLOT    51u

/* Send+Grant capability on the root task's CHILD-SPAWN FAULT-HANDLER
 * INSTALLER endpoint -- a DISTINCT endpoint object from the root task's
 * fault endpoint, which this PD holds no capability to at all.
 *
 * Why this is not simply a copy of the fault endpoint. Probe 2's marker
 * is emitted by root when a message bearing AOS_CHILD_SPAWN_PROBE_BADGE,
 * the seL4_Fault_VMFault label and the right MRs arrives on root's fault
 * endpoint. Until v0.6.0 root minted that badged fault endpoint straight
 * into this slot, which handed the parent SEND rights on the very
 * endpoint the oracle listens to: the parent could have produced the
 * marker with a hand-built seL4_Send. Stripping send rights from that
 * mint is not an option -- seL4's MCS validFaultHandler() requires a
 * fault-handler capability to carry Send plus Grant or GrantReply, and a
 * no-send mint makes seL4_TCB_SetSchedParams fail with
 * seL4_InvalidCapability (measured; see the PR for the boot output).
 *
 * So the badged fault endpoint never leaves root's own CSpace. Instead
 * the parent CALLS root here, handing over its freshly created child's
 * TCB capability, and ROOT performs the seL4_TCB_SetSchedParams that
 * installs the badged fault handler on that TCB. seL4 writes a fault
 * handler into the TCB object, not into any CSpace, so after the call
 * neither the parent nor the child can name it.
 *
 * What this still permits, stated plainly: the parent chooses WHICH TCB
 * it presents. Root cannot tell one of the parent's threads from
 * another, so a malicious PD in this position could present a thread of
 * its own and have it take a genuine read fault at
 * AOS_CHILD_SPAWN_WITHHELD_VA. The marker therefore proves "a thread
 * created by this PD really took an unmapped-read fault at that exact
 * address, as reported by the kernel" -- it no longer proves anything
 * about a message this PD composed. Fabricating the event without a real
 * fault is now impossible; choosing which real faulting thread carries
 * the badge is not. */
#define AOS_CHILD_SPAWN_INSTALL_EP_SLOT       52u

/* Badge root mints AOS_CHILD_SPAWN_INSTALL_EP_SLOT with. Root's installer
 * service accepts only this badge, so an unbadged or differently badged
 * sender cannot drive it. It is NOT the probe badge: the installer
 * endpoint is a different object from the fault endpoint, and no badge on
 * it can ever appear in root's fault loop. */
#define AOS_CHILD_SPAWN_INSTALL_BADGE      0xC419u

/* Message label for the one request the installer endpoint understands:
 * "install your badged fault handler on the TCB in capability slot 0 of
 * this message". Root replies with label 0 on success and label 1 on
 * failure. */
#define AOS_CHILD_SPAWN_INSTALL_LABEL      0xC41Au

/* The parent's ORIGINAL capability to the frame it endows the child with
 * (Probe 1). The parent keeps this one so that, after the child has
 * signalled, it can map the SAME physical frame into its own VSpace again
 * and read the child's response: a frame capability records at most one
 * mapping, so the capability the child's mapping was made from has to be
 * a different one -- hence the copy below. */
#define AOS_CHILD_SPAWN_GIFT_FRAME_SLOT       53u

/* The copy of the gift frame capability that is actually mapped into the
 * child's VSpace and minted (rights-reduced) into the child's CNode.
 * Deriving the child's authority from a COPY rather than from the
 * parent's original is not a security property -- both name the same
 * object and seL4 treats them identically -- it is purely so the parent
 * retains an independently mappable capability to read the response
 * through. */
/* On receipt of the child badge, the parent unmaps this copy and
 * deletes child slot 11 before reading through the original. The child
 * holds no VSpace capability, aliases or alternate frame slots. */
#define AOS_CHILD_SPAWN_GIFT_COPY_SLOT        54u

/* Permanently EMPTY slot in the parent's own CNode. Probe 3's doomed
 * spawn declares (falsely) that it holds a capability here and asks to
 * endow a derivative of it. Task 1's validator cannot catch that -- it
 * compares a request against a caller-asserted holdings declaration, and
 * both sides of this one agree -- so the lie survives until
 * seL4_CNode_Mint resolves the slot and fails. That is exactly the point:
 * the kernel, not the declaration, is the enforcement boundary. Nothing
 * ever places a capability here. */
#define AOS_CHILD_SPAWN_ABSENT_SLOT           55u

/* First of AOS_CHILD_SPAWN_SCRATCH_COUNT (>= AOS_CHILD_SPAWN_SCRATCH_SLOTS
 * from child_spawn.h) contiguous FREE slots in the parent's own CNode
 * that aos_child_spawn() may stage new objects into. */
#define AOS_CHILD_SPAWN_SCRATCH_BASE          56u
#define AOS_CHILD_SPAWN_SCRATCH_COUNT         24u

/* Scratch VA, in the PARENT's OWN VSpace, used only transiently to write
 * the child's image bytes and the Probe 1 pattern into freshly retyped
 * frames before they are unmapped from the parent and handed to the
 * child, and once more at the end to read the child's response back.
 * Chosen clear of every fixed VA a normal service PD already uses
 * (0x400000 own image, 0x10000000 own IPC buffer, plus whatever
 * pd_vspace.c placed its own stack at). */
#define AOS_CHILD_SPAWN_PARENT_SCRATCH_VA  0x20000000UL

/* Radix, in bits, of child_spawn_parent's own CNode (pd_desc_t.
 * cnode_size_bits in system_desc_aarch64.c). */
#define AOS_CHILD_SPAWN_PARENT_CNODE_BITS      8u

/* First of 4 slots, just past aos_child_spawn()'s own scratch range, that
 * child_spawn_parent.c uses ONLY for itself: retyping the intermediate
 * page-table objects AOS_CHILD_SPAWN_PARENT_SCRATCH_VA needs in the
 * PARENT's OWN VSpace before it can map a frame there. Root's normal
 * per-PD VSpace construction (pd_vspace_create) only covers a PD's ELF
 * image, stack, and IPC buffer regions -- an address the PD picks for
 * itself at run time, like this scratch VA, has no page table until
 * something retypes one, the same reason aos_child_spawn() retries its
 * own mappings on seL4_FailedLookup (see child_spawn.c's
 * aos_pt_map_retrying). Only the FIRST mapping at this VA consumes any of
 * these slots; later map/unmap cycles at the same VA reuse the page
 * tables already installed. */
#define AOS_CHILD_SPAWN_PARENT_SCRATCH_PT_BASE 80u

/* Replacement and Ethernet tile tests. Root retains scheduling control. Slot 48
 * stays empty and the single preconfigured context survives pool revoke. */
#define AOS_CHILD_REUSE_SC_SLOT 84u
#define AOS_CHILD_REUSE_BUDGET_US 10000u
#define AOS_CHILD_REUSE_PERIOD_US 1000000u

/*
 * Pin the whole fixed-slot layout at compile time, same style
 * system_desc.h:305 already uses for its own slot ordering. This is
 * exactly the class of bug the implementer hit by booting (self-ref and
 * content-frame slots originally overlapped the scratch range) --
 * without these asserts, nothing notices if a future edit renumbers one
 * constant and creates a silent overlap again.
 */
_Static_assert(AOS_CHILD_SPAWN_SELF_TCB_SLOT > AOS_CHILD_SPAWN_SELF_CNODE_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_POOL_SLOT > AOS_CHILD_SPAWN_SELF_TCB_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_ASID_POOL_SLOT > AOS_CHILD_SPAWN_POOL_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_SCHEDCONTROL_SLOT > AOS_CHILD_SPAWN_ASID_POOL_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_PARENT_NTFN_SLOT > AOS_CHILD_SPAWN_SCHEDCONTROL_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_SELF_VSPACE_SLOT > AOS_CHILD_SPAWN_PARENT_NTFN_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_CONTENT_FRAME_SLOT > AOS_CHILD_SPAWN_SELF_VSPACE_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_INSTALL_EP_SLOT > AOS_CHILD_SPAWN_CONTENT_FRAME_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_GIFT_FRAME_SLOT > AOS_CHILD_SPAWN_INSTALL_EP_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_GIFT_COPY_SLOT > AOS_CHILD_SPAWN_GIFT_FRAME_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_ABSENT_SLOT > AOS_CHILD_SPAWN_GIFT_COPY_SLOT,
               "child-spawn fixed slots must be strictly ordered");
_Static_assert(AOS_CHILD_SPAWN_SCRATCH_BASE > AOS_CHILD_SPAWN_ABSENT_SLOT,
               "aos_child_spawn()'s own scratch range must start strictly "
               "above every fixed boot-time grant slot, or its internal "
               "retypes will clobber a capability child_spawn_parent.c "
               "still needs");
_Static_assert(AOS_CHILD_SPAWN_PARENT_SCRATCH_PT_BASE >=
               AOS_CHILD_SPAWN_SCRATCH_BASE + AOS_CHILD_SPAWN_SCRATCH_COUNT,
               "child_spawn_parent.c's own page-table scratch range must "
               "not overlap aos_child_spawn()'s internal scratch range");
_Static_assert(AOS_CHILD_SPAWN_PARENT_SCRATCH_PT_BASE + 4u <
               (1u << AOS_CHILD_SPAWN_PARENT_CNODE_BITS),
               "child_spawn_parent's whole slot layout must fit inside its "
               "own CNode");


/* ── Child-side layout (chosen by the parent, not granted by root --
 * the child does not exist until the parent creates it) ───────────────── */

/* Radix, in bits, of the CHILD's own CNode. Small: it holds only the MCS
 * reply slot (9, reserved -- see system_desc.h) and its two endowed
 * capabilities. */
#define AOS_CHILD_SPAWN_CHILD_CNODE_BITS       6u

/* Slots in the CHILD's own CNode where the endowed derivatives land.
 * aos_child_spawn() places endowment entry i at
 * req->endow_child_base_slot + i, so these must be consecutive and must
 * match the order of the aos_endowment_t entries in parent_pd.c. */
#define AOS_CHILD_SPAWN_CHILD_NTFN_SLOT       10u
#define AOS_CHILD_SPAWN_CHILD_FRAME_SLOT      11u

_Static_assert(AOS_CHILD_SPAWN_CHILD_FRAME_SLOT ==
               AOS_CHILD_SPAWN_CHILD_NTFN_SLOT + 1u,
               "endowed child slots are assigned consecutively from "
               "endow_child_base_slot, in aos_endowment_t order");
_Static_assert(AOS_CHILD_SPAWN_CHILD_FRAME_SLOT <
               (1u << AOS_CHILD_SPAWN_CHILD_CNODE_BITS),
               "endowed child slots must fit inside the child's CNode");

/* VA, in the child's freshly built VSpace, of its one content page --
 * also its entry point. Matches the standard PD link address
 * (tools/ld/agentos.ld's `. = 0x400000`) purely so the payload blob is
 * linked at the address it will actually run at; this has nothing to do
 * with the real PD-loading path, which this child never goes through. */
#define AOS_CHILD_SPAWN_CONTENT_VA     0x400000UL
#define AOS_CHILD_SPAWN_ENTRY_VA       0x400000UL

/* VA of the child's stack: top of a single fresh page, far from the
 * content page so the two mappings' page-table retypes are independent. */
#define AOS_CHILD_SPAWN_STACK_VA_TOP   0x500000UL

/* VA, in the CHILD's VSpace, of the endowed "gift" frame (Probe 1). The
 * parent maps it there through aos_child_spawn_req_t.extra_maps, BEFORE
 * the child is started, so the child's whole endowment -- mapped memory
 * and minted capabilities alike -- is complete before it can execute a
 * single instruction. */
#define AOS_CHILD_SPAWN_GIFT_VA        0x600000UL

/* VA, in the CHILD's VSpace, that the parent deliberately NEVER maps and
 * never endows (Probe 2). The child's last act is a read here. It must be
 * page-aligned and must be the exact address the root task's fault oracle
 * compares against (main.c's ROOT_PROBE_ADDRESS): on AArch64 the VMFault
 * message reports the faulting address exactly, so an off-by-anything
 * read would not satisfy the probe. */
#define AOS_CHILD_SPAWN_WITHHELD_VA    0x700000UL

_Static_assert(AOS_CHILD_SPAWN_GIFT_VA != AOS_CHILD_SPAWN_WITHHELD_VA &&
               AOS_CHILD_SPAWN_GIFT_VA != AOS_CHILD_SPAWN_CONTENT_VA &&
               AOS_CHILD_SPAWN_WITHHELD_VA != AOS_CHILD_SPAWN_STACK_VA_TOP,
               "the withheld page must not collide with anything the child "
               "was actually given, or Probe 2 proves nothing");

/* VA of the child's IPC buffer. MUST be 0x10000000 -- this is not a free
 * choice: the child is linked against pd_entry.c, whose _start()
 * unconditionally redirects __sel4_ipc_buffer to PD_IPC_BUF_VA ==
 * 0x10000000 before calling pd_main(). Mapping the IPC frame anywhere else
 * would leave the child's IPC buffer pointer aimed at a page that was
 * never mapped.
 *
 * Note it is the child's OWN pd_entry object (built from the same source
 * with -DAGENTOS_LOG_RINGS filtered out, and linked without
 * rust_pd_memory.o and with --nmagic), NOT the pd_entry.o every other
 * service PD shares. That is not a stylistic difference: the shared
 * object's _start() dereferences AOS_LOG_CONFIG_VA, which this domain was
 * never endowed, and faults before pd_main(). See the long comment at the
 * top of tests/child-spawn/child_pd.c and the child_spawn_child.elf rule
 * in kernel/agentos-root-task/Makefile before changing the link line. */
#define AOS_CHILD_SPAWN_IPC_BUF_VA     0x10000000UL

/* Priority the parent grants its child. Below the parent's own so the
 * parent (which must still run to observe the child's signal) is never
 * starved by it. */
#define AOS_CHILD_SPAWN_CHILD_PRIORITY         50u

/* Badge the parent mints the child's endowed capabilities with. */
#define AOS_CHILD_SPAWN_BADGE              0xC417u

/* Badge on the fault-endpoint capability root installs -- itself, from
 * its OWN CSpace -- on the child's TCB, and the only badge main.c's fault
 * oracle accepts for this probe. No PD holds a capability bearing it, or
 * indeed any capability to root's fault endpoint, so no PD can place this
 * badge on root's fault loop; only the kernel can, by delivering a fault
 * from the thread whose TCB carries the handler. Distinct from
 * AOS_CHILD_SPAWN_BADGE so a fault arriving on the wrong endpoint cannot
 * be confused with the child's own endowment badge, and from
 * AOS_CHILD_SPAWN_INSTALL_BADGE, which rides a different endpoint object
 * entirely. */
#define AOS_CHILD_SPAWN_PROBE_BADGE        0xC418u

_Static_assert(AOS_CHILD_SPAWN_PROBE_BADGE != AOS_CHILD_SPAWN_BADGE &&
               AOS_CHILD_SPAWN_PROBE_BADGE != AOS_CHILD_SPAWN_INSTALL_BADGE,
               "the fault-probe badge must be distinguishable from the "
               "endowment badge and from the installer badge");

/* ── Probe 1 payload ────────────────────────────────────────────────────
 *
 * The parent writes PATTERN0/PATTERN1 at offsets 0 and 8 of the gift
 * frame before the child exists. The child checks both for exact
 * equality, and only then writes its response at
 * AOS_CHILD_SPAWN_RESP_OFF: a magic word, the physical address
 * seL4_ARM_Page_GetAddress returned for its OWN endowed frame CAPABILITY,
 * and the bitwise complement of each pattern word. The parent verifies
 * all five including the generation complement, comparing the reported physical address against the one its
 * own capability reports -- which is what makes this "the child used the
 * capability we gave it" rather than merely "something wrote to a page".
 */
#define AOS_CHILD_SPAWN_PATTERN0   0xA6C417D300F0E1D2ULL
#define AOS_CHILD_SPAWN_PATTERN1   0x5A3BE82CFF0F1E2DULL
#define AOS_CHILD_SPAWN_RESP_OFF   2048u
/* Separate negative test only. A store just past the five reply words
 * must fault once the parent has removed the child mapping. */
#define AOS_CHILD_SPAWN_LATE_VA (AOS_CHILD_SPAWN_GIFT_VA + AOS_CHILD_SPAWN_RESP_OFF + 40u)
_Static_assert(AOS_CHILD_SPAWN_RESP_OFF + 48u <= 4096u, "late store inside gift");
#define AOS_CHILD_SPAWN_LATE_FAULT "[rt] child-spawn: revoked gift write fault verified\n"
#define AOS_CHILD_SPAWN_HANDOFF "[child-spawn-parent] OK: gift mapping and child slot removed before validation\n"
/* Gift word 2 is the generation, response word 4 its complement. Zero
 * selects the terminal, root-observed withheld-page fault probe. */
#define AOS_CHILD_GENERATIONS 100u
/* QEMU virt uses CNTFRQ=62.5 MHz. One pair per generation, under pressure.
 * Serial format: generation, baseline ticks, traced ticks (decimal). */
#define AOS_CHILD_PAIR_PREFIX "peer-ticks "
#define AOS_CHILD_BATCH_PREFIX "batch-ticks "
#define AOS_CHILD_DRAIN_PREFIX "peer-drain "
/* Equal-work diagnostic. Both labels measure untraced STATUS calls. */
#define AOS_CHILD_CONTROL_PEER "control-peer "
#define AOS_CHILD_CONTROL_BATCH "control-batch "
#define AOS_CHILD_CONTROL_MARKER "[child-spawn-parent] lab equal work v1\n"
/* Failed paired drain only. Decimal generation then guest counter ticks
 * for direct publication, intervening control, batch with drain, total.
 * Total also includes the untimed transitions between these segments. */
#define AOS_CHILD_EXPIRED_PREFIX "peer-expired "
/* Immediately before peer-expired: generation, batch ticks before
 * Signal, ticks in Signal, yield count, pair age at the first expired
 * wait poll (zero if the loop saw an empty ring before timing out). */
#define AOS_CHILD_CUTOFF_PREFIX "peer-cutoff "
#define AOS_CHILD_WINDOW_PREFIX "window-ticks "
/* Adjacent deadline failure. Generation, traced flag, direct ticks,
 * batch ticks (including any drain), total ticks including transition. */
#define AOS_CHILD_WINDOW_EXPIRED "window-expired "
#define AOS_CHILD_WINDOW_DONE "[child-spawn-parent] contiguous 65-call windows\n"
#define AOS_CHILD_P99_PREFIX "peer-p99-phases "
/* Generation, plain and traced ticks through checked STATUS return. */
#define AOS_CHILD_IPC_PREFIX "peer-ipc "
#ifdef AGENTOS_TRACE_EARLY
#define AOS_CHILD_PAIRED_DONE "[child-spawn-parent] paired trace publication 100 final signals\n"
#else
#define AOS_CHILD_PAIRED_DONE "[child-spawn-parent] paired trace publication 100 signals\n"
#endif
#define AOS_CHILD_BATCH_SIZE 64u
/* Lab only. Generation and cumulative ticks after 16, 32, 48, 64 decisions. */
#define AOS_CHILD_PLAIN_SLICES "plain-slices "
#define AOS_CHILD_TRACED_SLICES "traced-slices "
#define AOS_CHILD_SLICES_MARKER "[child-spawn-parent] lab batch slices v3\n"
/* Generation, arm, then (sum, maximum, count >= 25 ms) for allowed
 * and denied STATUS wrappers in that order. All durations in guest ticks. */
#define AOS_CHILD_CALL_SLICES "call-slices "
/* Generation, ticks to Signal entry and ticks to its return from batch start. */
#define AOS_CHILD_SIGNAL_SLICES "signal-slices "
#define AOS_CHILD_SERVICE_BUDGET_US 2000u
#define AOS_CHILD_SERVICE_PERIOD_US 50000u
/* Parent, serial, collector in that order. Only after all three bindings. */
#define AOS_CHILD_REFILL_BOUND "[rt] trace refills 56/56/56 flags 0/0/0\n"
#define AOS_CHILD_SCHEDULE_BOUND "[rt] trace SC bound parent serial collector 2000/50000 us extra refills priorities 150/225/235\n"
/* Ordinary parent only. Preserve 1% while refilling within the peer deadline. */
#define AOS_CHILD_PARENT_BUDGET_US 2500u
#define AOS_CHILD_PARENT_PERIOD_US 250000u
#define AOS_CHILD_NORMAL_BOUND "[rt] serial 5000/500000 parent 2500/250000 us bound priorities 225/150\n"
#define AOS_CHILD_SHORT_BUDGET_US 5000u
#define AOS_CHILD_SHORT_PERIOD_US 500000u
#define AOS_CHILD_SHORT_DONE "[child-spawn-parent] short serial profile 5000/500000 us\n"
#define AOS_CHILD_COLLECTOR_READY "pressure collector ready\n"
/* One character per validated reply, A for admitted, D for denied.
 * Slot zero probes rotate with the generation, every sixteenth call. */
#define AOS_CHILD_BATCH_DONE "[child-spawn-parent] OK: 100 ordered batches of 64 status outcomes\n"
#define AOS_CHILD_PEER_HZ 62500000u
#define AOS_CHILD_PAIR_DONE "[child-spawn-parent] OK: 100 paired serial samples below one second at 62500000 Hz\n"
#define AOS_CHILD_MARKER_PEER \
    "[child-spawn-parent] OK: foreign slot and malformed status denied, 100 serial reply pairs under pressure\n"
/* Dedicated test-only slots. Exhaust 16 KiB chunks after spawn, before IPC. */
#define AOS_CHILD_PRESSURE_BASE 160u
_Static_assert(AOS_CHILD_REUSE_SC_SLOT >= AOS_CHILD_SPAWN_PARENT_SCRATCH_PT_BASE + 4u &&
               AOS_CHILD_REUSE_SC_SLOT < AOS_CHILD_PRESSURE_BASE, "retained context slot");
#define AOS_CHILD_CHUNK_BITS 14u
#define AOS_CHILD_CHUNKS (1u << (AOS_CHILD_SPAWN_POOL_BITS - AOS_CHILD_CHUNK_BITS))
#define AOS_CHILD_PAIRED_CHUNKS 60u
_Static_assert(AOS_CHILD_PAIRED_CHUNKS > 0 && AOS_CHILD_PAIRED_CHUNKS < AOS_CHILD_CHUNKS,
               "paired group must leave room for a final refusal");
#define AOS_CHILD_PRESSURE_DONE "[child-spawn-parent] OK: 100 groups of 60 chunks, no 61st chunk, boundary slots revoked\n"
_Static_assert(AOS_CHILD_PRESSURE_BASE > AOS_CHILD_SPAWN_PARENT_SCRATCH_PT_BASE + 4u &&
               AOS_CHILD_PRESSURE_BASE + AOS_CHILD_CHUNKS < (1u << AOS_CHILD_SPAWN_PARENT_CNODE_BITS),
               "pressure slots must fit outside staging slots");
_Static_assert(AOS_CHILD_GENERATIONS == 100u, "update the host oracle together");
#define AOS_CHILD_MARKER_RECLAIMED \
    "[child-spawn-parent] OK: 100 pool exhaustion and revocation cycles, absent stale caps and clean pages\n"
#define AOS_CHILD_SPAWN_RESP_MAGIC 0xC417C417C417C417ULL

_Static_assert(AOS_CHILD_SPAWN_RESP_OFF >= 24u &&
               AOS_CHILD_SPAWN_RESP_OFF + 40u <= 4096u,
               "the child's response must not overlap the pattern and must "
               "stay inside the one endowed page");

/* ── Endowment kinds ────────────────────────────────────────────────────
 *
 * contracts/endowment_contract.h leaves aos_endow_cap_t.kind a
 * caller-defined enumeration compared only for equality. This demo
 * numbers its kinds as aos_authority_kind_t values so the
 * endowment-delta ledger (platform/endow_ledger.h) can fold them straight
 * into a T4 authority snapshot without a second translation table that
 * could silently disagree with authority_kindmap.c.
 */
#define AOS_CHILD_SPAWN_KIND_NOTIFICATION  ((uint32_t)AOS_AUTHORITY_KIND_NOTIFICATION)
#define AOS_CHILD_SPAWN_KIND_FRAME         ((uint32_t)AOS_AUTHORITY_KIND_FRAME)

/* How the child appears in the parent's endowment-delta ledger, and
 * therefore in the merged authority report Probe 4 asserts on. The index
 * is the PARENT's own numbering of its children -- nothing outside the
 * parent assigns or validates it (see platform/endow_ledger.h). */
#define AOS_CHILD_SPAWN_CHILD_INDEX        1u
#define AOS_CHILD_SPAWN_CHILD_NAME         "child_spawn_child"

/* Greppable boot-log markers (see cap_lend_test.h for why these exist: a
 * mint/map/configure/endow failure and success are otherwise
 * indistinguishable in the boot log, which would make any later proof
 * vacuous). child_spawn_parent emits these over the normal serial channel
 * every PD already has (SVC_ID_SERIAL init EP); the child has no serial
 * capability of its own -- it was never endowed one -- so everything the
 * child proves reaches the log through the parent or, for Probe 2,
 * through the root task. */

/* Probe 3: the doomed spawn was refused at the endowment step and left
 * nothing running. */
#define AOS_CHILD_SPAWN_MARKER_ENDOW_FAIL \
    "[child-spawn-parent] OK: endowment failed, child never started, ledger empty\n"

/* Probe 1: the child read the exact pattern, invoked its endowed frame
 * capability, and signalled back through its endowed notification; the
 * parent verified the response byte for byte. */
#define AOS_CHILD_SPAWN_MARKER_OK \
    "[child-spawn-parent] OK: child used endowment, response and paddr verified\n"

/* Probe 4: the endowment-delta ledger, rendered through T4's authority
 * snapshot formatter. The line between these two markers is the actual
 * aos_authority_format() output and is what the test asserts on. */
#define AOS_CHILD_SPAWN_MARKER_LEDGER_BEGIN \
    "[child-spawn-parent] endowment delta (report, not proof; seL4 has no cap enumeration):\n"
#define AOS_CHILD_SPAWN_MARKER_LEDGER_OK \
    "[child-spawn-parent] OK: ledger reports 1 child, 2 endowed capabilities\n"

#define AOS_CHILD_SPAWN_MARKER_FAIL_SPAWN \
    "[child-spawn-parent] FAIL: aos_child_spawn\n"

/* Probe 2's marker is emitted by the ROOT TASK's fault oracle, never by
 * the parent or the child (main.c's AGENTOS_CHILD_SPAWN_TEST ROOT_PROBE_*
 * block): the child cannot report its own fault, and the parent CANNOT
 * claim one happened -- it holds no capability to root's fault endpoint,
 * so the only way this badge reaches root's fault loop is a kernel fault
 * IPC from a thread whose TCB root itself configured. What the parent
 * still controls is WHICH of its threads that is; see
 * AOS_CHILD_SPAWN_INSTALL_EP_SLOT. */
#define AOS_CHILD_SPAWN_MARKER_ROOT_FAULT_VERIFIED \
    "[rt] child-spawn: expected withheld-page fault verified\n"

/* Emitted by the ROOT TASK when it has installed its own badged fault
 * endpoint on the TCB the parent handed it over
 * AOS_CHILD_SPAWN_INSTALL_EP_SLOT. Asserted by the test so that the
 * delegated-install path is demonstrably the one that ran: if root ever
 * fell back to handing the parent a sendable copy, this line would be
 * absent and the test would fail even though Probe 2's own marker still
 * appeared. */
#define AOS_CHILD_SPAWN_MARKER_ROOT_FAULT_EP_INSTALLED \
    "[rt] child-spawn: root installed child fault handler\n"
