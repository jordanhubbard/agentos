/*
 * system_desc.h — compile-time system topology descriptor for the root task
 *
 * Defines the static system description passed to the root task boot sequence.
 * One system_desc_t is provided per supported board/architecture in the
 * corresponding system_desc_<arch>.c file.
 *
 * The system description lists every protection domain (PD) that the root task
 * must create, configure, and start during boot.  It also lists the initial
 * endpoints that each PD should receive minted copies of.
 *
 * Ordering within system_desc_t.pds[] is significant: the root task starts PDs
 * in array order.  The nameserver (pd[0]) must be first so that subsequent PDs
 * can register with it before they begin normal operation.
 *
 * Copyright (c) 2026 The agentOS Project
 * SPDX-License-Identifier: BSD-2-Clause
 */

#pragma once

#include <stdint.h>

/* ── Maximum table sizes ──────────────────────────────────────────────────── */

#define PD_MAX_NAME_LEN       32u  /* max length of pd_desc_t.name (with NUL)   */
#define PD_MAX_ELF_PATH       64u  /* max length of pd_desc_t.elf_path (NUL)    */
#define PD_MAX_INIT_EPS       10u  /* CC: eight normal, optional fault + native test */
#define PD_MAX_IRQS            8u  /* max hardware IRQs bound per PD            */
#define PD_MAX_DEVICE_FRAMES   4u  /* max MMIO device frames distributed per PD */
#define PD_MAX_MEMORY_REGIONS  3u  /* max large RAM regions mapped per PD       */
#define SYSTEM_MAX_PDS        64u  /* max PDs per system description             */

/*
 * PD_IRQHANDLER_SLOT_BASE — first CNode slot in a PD's own CNode reserved for
 * seL4 IRQ handler capabilities distributed by the root task during boot.
 *
 * Slot layout within the PD's CNode:
 *   Slots  0 .. 8, 10 ...          — initial endpoint caps (pd_init_ep_t)
 *   Slot   9                       — MCS reply object (see sel4_ipc.h)
 *   Slots 64 .. 64+PD_MAX_IRQS-1   — IRQ handler caps (one per irq_desc_t)
 *
 * 64 is chosen to sit above the well-known endpoint slots and below the
 * practical CNode capacity.  PDs that need IRQ handler caps must be created
 * with cnode_size_bits >= 7 (128 slots).
 */
#define PD_IRQHANDLER_SLOT_BASE  64u

/* ── memory_region_desc_t ────────────────────────────────────────────────── */

/*
 * memory_region_desc_t — one large anonymous RAM region to map into a PD.
 *
 * The root task allocates 2 MB large pages from the untyped pool and maps them
 * into the PD's VSpace at [vaddr, vaddr+size).  Both vaddr and size must be
 * 2 MB-aligned (multiples of 2097152).
 *
 * After mapping, the PD can read/write the region like normal RAM.  This is
 * used to give VMM PDs their guest RAM window (e.g. 256 MB at 0x40000000 on
 * AArch64 for the primary guest VMM's guest_ram_vaddr).
 *
 * Fields:
 *   vaddr     target virtual address in the PD VSpace (2 MB aligned)
 *   size      total size in bytes (2 MB aligned; must be >= 2 MB)
 *   writable  1 = read/write, 0 = read-only
 *   name      human-readable label (for diagnostics)
 */
typedef struct {
    uint64_t    vaddr;    /* target VA (2 MB aligned)   */
    uint32_t    size;     /* region size (2 MB aligned) */
    uint8_t     writable; /* 1 = R/W, 0 = R/O           */
    char        name[19]; /* debug label                */
} memory_region_desc_t;

/* ── device_frame_desc_t ─────────────────────────────────────────────────── */

/*
 * device_frame_desc_t — one MMIO device frame to map into a PD's CSpace.
 *
 * The root task looks up a device-memory untyped cap covering paddr, retypes
 * it into a frame, and mints a copy into the PD's CNode at cnode_slot.
 * The PD then maps the frame at a chosen VA to access the MMIO registers.
 *
 * Fields:
 *   paddr       physical base address of the device MMIO region (page-aligned)
 *   size_bits   log2 of the region size (e.g. 12 for 4 KB, 16 for 64 KB)
 *   cnode_slot  slot in the PD's CNode where the frame cap lands
 *   name        human-readable label for diagnostics (e.g. "virtio-net")
 */
typedef struct __attribute__((packed)) {
    uint64_t paddr;       /* physical address of device MMIO region          */
    uint8_t  size_bits;   /* log2 of region size in bytes                    */
    uint8_t  cnode_slot;  /* destination slot in the PD's own CNode          */
    char     name[14];    /* human-readable label                            */
} device_frame_desc_t;

/* ── irq_desc_t ───────────────────────────────────────────────────────────── */

/*
 * irq_desc_t — compile-time descriptor for one hardware IRQ bound to a PD.
 *
 * The root task calls seL4_IRQControl_Get during boot to obtain an IRQ handler
 * capability for each irq_desc_t entry and places it into the PD's CNode at
 * slot (PD_IRQHANDLER_SLOT_BASE + index).
 *
 * Fields:
 *   irq_number   hardware IRQ number (GIC SPI number on AArch64)
 *   ntfn_badge   badge value placed on the PD's notification object for this
 *                IRQ; the PD dispatches on this badge in its notification loop
 *   name         human-readable label for diagnostics (e.g. "virtio-net")
 *
 * Size: 4 + 4 + 16 = 24 bytes (packed).
 */
typedef struct __attribute__((packed)) {
    uint32_t irq_number;  /* hardware IRQ number                        */
    uint32_t ntfn_badge;  /* badge on the PD's notification for this IRQ */
    char     name[16];    /* human-readable label, e.g. "virtio-net"    */
} irq_desc_t;

_Static_assert(sizeof(irq_desc_t) == 24u,
               "irq_desc_t must be exactly 24 bytes");

/* ── pd_init_ep_t ─────────────────────────────────────────────────────────── */

/*
 * pd_init_ep_t — one initial endpoint capability to mint into a PD's CNode.
 *
 * Fields:
 *   service_id   identifies which service endpoint to badge and distribute;
 *                matches the service_id used by ep_alloc_for_service()
 *   cnode_slot   the slot within the PD's own CNode where the minted cap lands
 */
typedef struct {
    uint16_t service_id;  /* service this endpoint belongs to */
    uint16_t cnode_slot;  /* destination slot in the PD's CNode */
} pd_init_ep_t;

/* ── pd_desc_t ────────────────────────────────────────────────────────────── */

/*
 * pd_desc_t — compile-time descriptor for one protection domain.
 *
 * Fields:
 *   name             human-readable PD name (for diagnostics and ELF lookup)
 *   elf_path         path/name used to locate the embedded ELF in BootInfo
 *   stack_size       desired stack size in bytes (must be page-aligned)
 *   cnode_size_bits  log2 of the number of slots in the PD's own CNode
 *   priority         seL4 scheduling priority (0 = lowest, 255 = highest)
 *   init_ep_count    number of entries in init_eps[]
 *   init_eps         initial endpoint capabilities distributed to this PD
 *   irq_count        number of hardware IRQs bound to this PD (0 = none)
 *   irqs             hardware IRQ descriptors; root task binds these at boot
 *                    and places handler caps at PD_IRQHANDLER_SLOT_BASE+i
 */
typedef struct {
    const char         name[PD_MAX_NAME_LEN];
    const char         elf_path[PD_MAX_ELF_PATH];
    uint32_t           stack_size;
    uint32_t           cnode_size_bits;
    uint8_t            priority;
    /*
     * self_svc_id — service ID for this PD's own listen endpoint, or 0 if the
     * PD has no server endpoint.  When non-zero, the root task calls
     * ep_alloc_for_service(self_svc_id) to obtain the endpoint, mints an
     * unbadged copy into the PD's CNode at PD_CNODE_SLOT_SELF_EP, and passes
     * PD_CNODE_SLOT_SELF_EP as arg0 (x0) to the PD thread.
     */
    uint8_t            self_svc_id;
    uint32_t           init_ep_count;
    pd_init_ep_t       init_eps[PD_MAX_INIT_EPS];
    uint8_t            irq_count;
    irq_desc_t         irqs[PD_MAX_IRQS];
    uint8_t            device_frame_count;
    device_frame_desc_t device_frames[PD_MAX_DEVICE_FRAMES];
    uint8_t            mr_count;
    memory_region_desc_t memory_regions[PD_MAX_MEMORY_REGIONS];
} pd_desc_t;

/* ── system_desc_t ────────────────────────────────────────────────────────── */

/*
 * system_desc_t — top-level system topology descriptor.
 *
 * Fields:
 *   pd_count  number of entries in pds[]
 *   pds       array of per-PD descriptors, in start order
 */
typedef struct {
    uint32_t        pd_count;
    const pd_desc_t pds[SYSTEM_MAX_PDS];
} system_desc_t;

/* ── Well-known service IDs ───────────────────────────────────────────────── */

/*
 * Service IDs used in pd_init_ep_t.service_id.
 * These values are stable and must not be renumbered without updating all
 * system description tables.
 */
#define SVC_ID_NAMESERVER      1u
#define SVC_ID_SERIAL          2u
#define SVC_ID_EVENTBUS        3u
#define SVC_ID_VIBE_ENGINE     4u
#define SVC_ID_CAP_BROKER      5u
#define SVC_ID_LOG_DRAIN       6u
#define SVC_ID_VFS_SERVER      7u
#define SVC_ID_NET_SERVER      8u
#define SVC_ID_BLOCK_SERVICE   9u
#define SVC_ID_TIMER          10u
#define SVC_ID_INIT_AGENT     11u
#define SVC_ID_IRQ_PD         12u
#define SVC_ID_TIMER_PD       13u
#define SVC_ID_NET_PD         14u   /* virtio-net driver PD                  */
#define SVC_ID_FB_PD          15u   /* framebuffer PD                        */
#define SVC_ID_GUEST_VMM_PRIMARY      16u   /* primary profile-backed VMM PD          */
#define SVC_ID_GUEST_VMM_SECONDARY    17u
#define SVC_ID_AGENTFS        18u   /* agentfs content-addressed object store */
#define SVC_ID_VIRTIO_BLK     19u   /* virtio block device driver PD          */
#define SVC_ID_VM_MANAGER     20u   /* multi-VM lifecycle manager PD          */
#define SVC_ID_CC_PD          21u   /* command-and-control relay PD           */
#define SVC_ID_USB_PD         22u   /* USB device service PD                  */
#define SVC_ID_FAULT_INJECT   23u   /* fault-injection test PD                */
#define SVC_ID_CONTROLLER     24u   /* controller (monitor) inbound server EP  */
#define SVC_ID_NET_VIRT       25u   /* network virtualizer PD (the only net mux) */
#define SVC_ID_BLK_VIRT       26u   /* block virtualizer PD (the only blk mux)   */
#define SVC_ID_SERIAL_VIRT    27u   /* serial queue virtualizer PD */
#define SVC_ID_NATIVE_RUST_PROBE 28u /* test-only Rust IPC service */
#define SVC_ID_OPERATOR_SESSION 29u /* native read-only serial client */
#define SVC_ID_FRAMEBUFFER_QUEUE 30u /* isolated surface queue service */
#define SVC_ID_FRAMEBUFFER_TEST0 31u
#define SVC_ID_FRAMEBUFFER_TEST1 32u
#define SVC_ID_INPUT_VIRT 33u /* isolated keyboard/pointer queue service */
#define SVC_ID_DISPLAY_RAMFB 34u /* QEMU fw_cfg display driver */
#define SVC_ID_X86_LIFECYCLE_PROBE 35u /* Qualification client; no device grants */
#define SVC_ID_X86_RUNNER 36u /* Private VMM execution context */
#define SVC_ID_X86_AP_RUNNER 37u /* Second private VMM execution context */
#define SVC_ID_X86_SECONDARY_RUNNER 38u /* Secondary guest bootstrap executor */
#define SVC_ID_X86_SECONDARY_AP_RUNNER 39u /* Secondary guest AP executor */
#define SVC_ID_ENTROPY_PD 40u /* virtio-rng driver PD */
#define SVC_ID_CAP_LEND_XFER 40u /* T5 cap-lend demonstration pair transfer EP (test image only) */
#define SVC_ID_CAP_LEND_BORROWER 41u /* T5 cap-lend borrower identity, for the Task 3 fault probe
                                       * (test image only) -- distinguishes cap_lend_borrower from
                                       * every other PD so the root task can mint it a badged fault
                                       * endpoint the way it does for SVC_ID_NATIVE_RUST_PROBE etc. */

/* Standard per-PD CNode slot assignments for well-known capabilities.
 * These are the slots at which each PD finds its initial endpoint caps. */
#define PD_CNODE_SLOT_NAMESERVER_EP   0u
#define PD_CNODE_SLOT_SERIAL_EP       1u
#define PD_CNODE_SLOT_EVENTBUS_EP     2u
#define PD_CNODE_SLOT_CAP_BROKER_EP   3u
#define PD_CNODE_SLOT_LOG_DRAIN_EP    4u
#define PD_CNODE_SLOT_GUEST_VMM_EP    5u
#define PD_CNODE_SLOT_FAULT_INJECT_EP 6u
/*
 * PD_CNODE_SLOT_SELF_EP — CNode slot in each PD's own CNode where the root
 * task places an unbadged copy of that PD's own server endpoint.  This is
 * passed as arg0 (x0) to the PD's _start, so pd_main(my_ep, ns_ep) receives
 * the correct listen endpoint without any nameserver lookup.
 *
 * Slot 7 is used because slots 0–6 are reserved for init_eps.
 */
#define PD_CNODE_SLOT_SELF_EP         7u

/* Slot 8 onwards: additional, PD-specific init_ep caps that don't fit the
 * standard reserved slots above.  Slot 9 is reserved by sel4_ipc.h for the
 * MCS reply object.  The slot number is independent of the init_eps[] array
 * index — main.c distributes each entry into the slot it names.  Only PDs
 * whose init_eps reference these slots receive the cap. */
#define PD_CNODE_SLOT_VIBE_ENGINE_EP  8u
#define PD_CNODE_SLOT_VM_MANAGER_EP   10u
#define PD_CNODE_SLOT_GUEST_VMM_PRIMARY_EP    11u
#define PD_CNODE_SLOT_GUEST_VMM_SECONDARY_EP  12u
/* agentos-7j5: cc_pd → controller (monitor) endpoint for MSG_AGENTPOOL_STATUS. */
#define PD_CNODE_SLOT_CONTROLLER_EP   13u
#define PD_CNODE_SLOT_NET_PD_EP       14u
/* VMM -> net_virt (ATTACH Call, KICK NBSend); net_pd -> net_virt (RX_READY). */
#define PD_CNODE_SLOT_NET_VIRT_EP     15u
/* blk_virt -> virtio_blk (chunked host I/O through the driver DMA window). */
#define PD_CNODE_SLOT_VIRTIO_BLK_EP   16u
/* VMM -> blk_virt (ATTACH Call, KICK NBSend). */
#define PD_CNODE_SLOT_BLK_VIRT_EP     17u
/* Serial control uses an endpoint; data wakeups use persistent notifications.
 * Root distribution and live client integration are being added separately. */
#define PD_CNODE_SLOT_SERIAL_VIRT_EP 18u
#define PD_CNODE_SLOT_SERIAL_VIRT_NOTIFY 19u
#define PD_CNODE_SLOT_SERIAL_PRIMARY_NOTIFY 20u
#define PD_CNODE_SLOT_SERIAL_SECONDARY_NOTIFY 21u
#define PD_CNODE_SLOT_NET_VIRT_NOTIFY 22u
#define PD_CNODE_SLOT_NET_NATIVE_NOTIFY 23u
#define PD_CNODE_SLOT_NATIVE_NET_WAIT 24u
#define PD_CNODE_SLOT_BLK_VIRT_NOTIFY 26u
#define PD_CNODE_SLOT_BLK_PRIMARY_NOTIFY 27u
#define PD_CNODE_SLOT_BLK_SECONDARY_NOTIFY 28u
#define PD_CNODE_SLOT_SERIAL_OPERATOR_NOTIFY 29u
#define PD_CNODE_SLOT_OPERATOR_WAIT 30u
/* Slot 31 belongs to the generic log-ring notification in every client PD. */
#define PD_CNODE_SLOT_FB_WAIT 32u
#define PD_CNODE_SLOT_FB_PEER_NOTIFY 33u /* service uses 33/34 for clients */
#define PD_CNODE_SLOT_INPUT_WAIT 36u
#define PD_CNODE_SLOT_INPUT_PEER_NOTIFY 37u /* service: two VMMs and CC */
#define PD_CNODE_SLOT_DISPLAY_WAIT 40u
#define PD_CNODE_SLOT_DISPLAY_PEER_NOTIFY 41u
#define PD_CNODE_SLOT_CC_IRQ_WAIT 42u /* receive-only CC transport IRQ */
_Static_assert(PD_CNODE_SLOT_CC_IRQ_WAIT > PD_CNODE_SLOT_DISPLAY_PEER_NOTIFY &&
               PD_CNODE_SLOT_CC_IRQ_WAIT < PD_IRQHANDLER_SLOT_BASE,
               "CC IRQ wait slot must not overlap device peer or handler slots");
#define PD_CNODE_SLOT_NET_PRIMARY_NOTIFY 43u
#define PD_CNODE_SLOT_NET_SECONDARY_NOTIFY 44u
#define PD_CNODE_SLOT_INPUT_VIRT_EP 45u
#define PD_CNODE_SLOT_FB_REBIND_EP 46u
_Static_assert(PD_CNODE_SLOT_FB_REBIND_EP>PD_CNODE_SLOT_INPUT_VIRT_EP &&
    PD_CNODE_SLOT_FB_REBIND_EP<PD_IRQHANDLER_SLOT_BASE,"framebuffer rebind endpoint slot");
_Static_assert(PD_CNODE_SLOT_INPUT_VIRT_EP > PD_CNODE_SLOT_NET_SECONDARY_NOTIFY &&
               PD_CNODE_SLOT_INPUT_VIRT_EP < PD_IRQHANDLER_SLOT_BASE,
               "input rebind endpoint must not overlap notifications or IRQ slots");
_Static_assert(PD_CNODE_SLOT_NET_PRIMARY_NOTIFY > PD_CNODE_SLOT_CC_IRQ_WAIT &&
               PD_CNODE_SLOT_NET_SECONDARY_NOTIFY < PD_IRQHANDLER_SLOT_BASE,
               "network notification slots must not overlap input, display or IRQ slots");
/* cc_pd -> entropy_pd (PPC), used only to relay MSG_CC_ENTROPY_GET so the
 * host-side QEMU test harness can reach entropy_pd's absent-device and
 * range-validation behavior through the existing CC socket bridge. */
#define PD_CNODE_SLOT_ENTROPY_PD_EP 47u
_Static_assert(PD_CNODE_SLOT_ENTROPY_PD_EP > PD_CNODE_SLOT_FB_REBIND_EP &&
               PD_CNODE_SLOT_ENTROPY_PD_EP < PD_IRQHANDLER_SLOT_BASE,
               "entropy relay endpoint must not overlap other slots or IRQ slots");
