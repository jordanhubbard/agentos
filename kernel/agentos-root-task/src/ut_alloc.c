/*
 * ut_alloc.c — seL4 untyped memory allocator for root-task boot
 *
 * Initialised once from seL4_BootInfo.  Maintains a flat table of non-device
 * untyped caps.  Each ut_alloc() call retypes one object out of the current
 * untyped cap; when that cap is exhausted seL4_Untyped_Retype returns
 * seL4_NotEnoughMemory and we advance to the next cap.
 *
 * ut_alloc_cap() maintains a separate slot cursor starting at bi->empty.start.
 * main.c advances the cursor past its static slot reservations (PD objects
 * and the EP pool) before any pd_vspace_create call allocates dynamic caps.
 *
 * Copyright (c) 2026 The agentOS Project
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include "ut_alloc.h"
#include "boot_info.h"

/* Either class may occupy every descriptor supplied by the kernel. Keeping
 * a smaller device table silently loses valid grants on fragmented boards. */
#define UT_MAX_CAPS \
    (sizeof(((seL4_BootInfo *)0)->untypedList) / sizeof(seL4_UntypedDesc))
#define DEV_UT_MAX UT_MAX_CAPS

typedef struct {
    seL4_CPtr cap;
    seL4_Word paddr;
    seL4_Word pages_used; /* watermark: how many 4 KB pages retyped so far */
    uint8_t   size_bits;
} ut_entry_t;

typedef struct {
    seL4_CPtr cap;
    seL4_Word paddr;
    seL4_Word pages_used; /* watermark: how many 4 KB pages retyped so far */
    uint8_t   size_bits;
} dev_ut_entry_t;

static ut_entry_t     g_ut[UT_MAX_CAPS];
static uint32_t       g_ut_count;
static uint32_t       g_ut_next;   /* index of the untyped cap currently in use */

static dev_ut_entry_t g_dev_ut[DEV_UT_MAX];
static uint32_t       g_dev_ut_count;

/* Free slot cursor — tracks bi->empty allocation */
static seL4_Word  g_slot_base;  /* bi->empty.start saved at init time */
static seL4_Word  g_slot_cur;   /* next slot to hand out via ut_alloc_slot() */
static seL4_Word  g_slot_end;   /* bi->empty.end (exclusive) */

void ut_alloc_observe(uint64_t *total, uint64_t *accounted_pages)
{
    *total = 0;
    *accounted_pages = 0;
    for (uint32_t i = 0; i < g_ut_count; i++) {
        *total += UINT64_C(1) << g_ut[i].size_bits;
        *accounted_pages += (uint64_t)g_ut[i].pages_used << 12;
    }
}

void ut_alloc_init(const seL4_BootInfo *bi)
{
    g_ut_count     = 0u;
    g_ut_next      = 0u;
    g_dev_ut_count = 0u;
    g_slot_base    = 0u;
    g_slot_cur     = 0u;
    g_slot_end     = 0u;

    if (!bi) {
        return;
    }

    /* Save free-slot region */
    g_slot_base = bi->empty.start;
    g_slot_cur  = bi->empty.start;
    g_slot_end  = bi->empty.end;

    uint32_t n = (uint32_t)(bi->untyped.end - bi->untyped.start);
    if (n > UT_MAX_CAPS) {
        n = UT_MAX_CAPS;
    }

    for (uint32_t i = 0u; i < n; i++) {
        const seL4_UntypedDesc *d = &bi->untypedList[i];
        if (d->isDevice) {
            if (g_dev_ut_count < DEV_UT_MAX) {
                g_dev_ut[g_dev_ut_count].cap        = bi->untyped.start + (seL4_CPtr)i;
                g_dev_ut[g_dev_ut_count].paddr      = d->paddr;
                g_dev_ut[g_dev_ut_count].pages_used = 0u;
                g_dev_ut[g_dev_ut_count].size_bits  = d->sizeBits;
                g_dev_ut_count++;
            }
            continue;
        }
        g_ut[g_ut_count].cap        = bi->untyped.start + (seL4_CPtr)i;
        g_ut[g_ut_count].paddr      = d->paddr;
        g_ut[g_ut_count].pages_used = 0u;
        g_ut[g_ut_count].size_bits  = d->sizeBits;
        g_ut_count++;
        if (g_ut_count >= UT_MAX_CAPS) {
            break;
        }
    }
}

seL4_Word ut_free_slot_base(void)
{
    return g_slot_base;
}

void ut_advance_slot_cursor(seL4_Word n_slots)
{
    g_slot_cur += n_slots;
    /* Guard against overflow past the empty region */
    if (g_slot_cur > g_slot_end) {
        g_slot_cur = g_slot_end;
    }
}

#ifdef AGENTOS_PC99_RECYCLE
#define CLIENT_SLOTS 256u
static seL4_CPtr client_pool, client_base, client_next;

int ut_client_begin(seL4_CPtr pool)
{
    if (!pool || client_pool) return 0;
    if (!client_base) {
        if (g_slot_end - g_slot_cur < CLIENT_SLOTS) return 0;
        client_base = g_slot_cur;
        g_slot_cur += CLIENT_SLOTS;
    }
    client_next = client_base;
    client_pool = pool;
    return 1;
}

int ut_client_slots_empty(seL4_CPtr probe)
{
    if (!client_base || client_pool) return 0;
    for (seL4_CPtr slot = client_base; slot < client_base + CLIENT_SLOTS; slot++) {
        if (seL4_CNode_Copy(seL4_CapInitThreadCNode, probe, 64,
                seL4_CapInitThreadCNode, slot, 64, seL4_AllRights) != seL4_FailedLookup)
            return 0;
    }
    return 1;
}

void ut_client_end(void)
{
    client_pool = seL4_CapNull;
}
#endif

seL4_Word ut_alloc_slot(void)
{
#ifdef AGENTOS_PC99_RECYCLE
    if (client_pool)
        return client_next < client_base + CLIENT_SLOTS ? client_next++ : seL4_CapNull;
#endif
    if (g_slot_cur >= g_slot_end) {
        return seL4_CapNull;
    }
    return g_slot_cur++;
}

static uint8_t ut_object_bits(uint32_t type, uint32_t size_bits)
{
    if (size_bits != 0u) {
        return (uint8_t)size_bits;
    }
    switch (type) {
    case seL4_TCBObject:
        return (uint8_t)seL4_TCBBits;
    case seL4_EndpointObject:
        return (uint8_t)seL4_EndpointBits;
    case seL4_NotificationObject:
        return (uint8_t)seL4_NotificationBits;
#ifdef CONFIG_KERNEL_MCS
    case seL4_ReplyObject:
        return (uint8_t)seL4_ReplyBits;
#endif
#if defined(seL4_ARM_VCPUObject)
    case seL4_ARM_VCPUObject:
        return (uint8_t)seL4_ARM_VCPUBits;
#endif
#if defined(AGENTOS_X86_VTX)
    case seL4_X86_VCPUObject:
        return (uint8_t)seL4_X86_VCPUBits;
    case seL4_X86_EPTPML4Object:
        return (uint8_t)seL4_X86_EPTPML4Bits;
    case seL4_X86_EPTPDPTObject:
        return (uint8_t)seL4_X86_EPTPDPTBits;
    case seL4_X86_EPTPDObject:
        return (uint8_t)seL4_X86_EPTPDBits;
    case seL4_X86_EPTPTObject:
        return (uint8_t)seL4_X86_EPTPTBits;
#endif
    case seL4_ARM_SmallPageObject:
        return 12u;
    case seL4_ARCH_LargePageObject:
        return (uint8_t)seL4_ARCH_LargePageBits;
    case seL4_ARCH_IntermediatePTObject:
#if !defined(__riscv)
    /*
     * On RISC-V both of these names expand to seL4_RISCV_PageTableObject
     * (include/boot_info.h: the VSpace root and an intermediate page table
     * are the same object type there), so listing both is a duplicate case
     * label and -Werror rejects it. They are genuinely distinct types on
     * AArch64 (ARM_PageTableObject vs ARM_VSpaceObject) and x86_64
     * (X64_PageTableObject vs X64_PML4Object), where both labels are
     * needed. Same answer either way -- both return seL4_PageTableBits.
     *
     * Pre-existing and unrelated to trust anchors; fixed here only because
     * it is the sole remaining thing between this branch and a RISC-V
     * build that compiles, which is how the T10 RISC-V regression went
     * unnoticed in the first place.
     */
    case seL4_ARM_VSpaceObject:
#endif
        return (uint8_t)seL4_PageTableBits;
    default:
        return 0u;
    }
}

seL4_Error ut_alloc(uint32_t   type,
                    uint32_t   size_bits,
                    seL4_CPtr  dest_cnode,
                    seL4_Word  dest_index,
                    uint32_t   dest_depth)
{
    (void)dest_depth;   /* depth is encoded in the dest_cnode path; unused here */
#ifdef AGENTOS_PC99_RECYCLE
    if (client_pool)
        return seL4_Untyped_Retype(client_pool, type, size_bits, dest_cnode,
                                   0u, 0u, dest_index, 1u);
#endif

    if (g_ut_count == 0u) {
        return seL4_NotEnoughMemory;
    }

    /*
     * Try each untyped cap starting from g_ut_next.  On seL4_NotEnoughMemory
     * advance to the next cap; any other error is fatal for this allocation.
     */
    uint32_t start = g_ut_next;
    for (uint32_t i = 0u; i < g_ut_count; i++) {
        uint32_t idx = (start + i) % g_ut_count;

        seL4_Error err = seL4_Untyped_Retype(
            g_ut[idx].cap,      /* untyped cap to retype                   */
            (seL4_Word)type,    /* object type                             */
            (seL4_Word)size_bits, /* size in bits (0 for fixed-size objs)  */
            dest_cnode,         /* root: destination CNode cap             */
            0u,                 /* node_index: no CSpace traversal         */
            0u,                 /* node_depth: 0 → root is the target CNode */
            dest_index,         /* node_offset: slot in the target CNode   */
            1u                  /* num_objects                             */
        );

        if (err == seL4_NoError) {
            uint8_t bits = ut_object_bits(type, size_bits);
            if (bits >= 12u) {
                g_ut[idx].pages_used += ((seL4_Word)1u << bits) >> 12u;
            }
            return seL4_NoError;
        }

        if (err == seL4_NotEnoughMemory || err == seL4_InvalidArgument) {
            /*
             * The current untyped is exhausted, too small, or no longer
             * aligned for this object size. Try the remaining untypeds.
             */
            g_ut_next = (idx + 1u) % g_ut_count;
            continue;
        }

        /* Capability and invocation errors are non-recoverable. */
        return err;
    }

    return seL4_NotEnoughMemory;
}

seL4_Error ut_alloc_phys_cap_typed(seL4_Word paddr,
                                    uint32_t  object_type,
                                    uint8_t   page_bits,
                                    seL4_CPtr *cap_out)
{
    if (!cap_out) {
        return seL4_InvalidArgument;
    }
    *cap_out = seL4_CapNull;

    if (page_bits < 12u || page_bits >= (sizeof(seL4_Word) * 8u)) {
        return seL4_InvalidArgument;
    }

    seL4_Word object_bytes = (seL4_Word)1u << page_bits;
    seL4_Word object_pages = object_bytes >> 12u;
    if ((paddr & (object_bytes - 1u)) != 0u) {
        return seL4_InvalidArgument;
    }

    for (uint32_t i = 0u; i < g_ut_count; i++) {
        seL4_Word ut_start = g_ut[i].paddr;
        seL4_Word ut_end   = ut_start + ((seL4_Word)1u << g_ut[i].size_bits);
        if (paddr < ut_start || paddr + object_bytes > ut_end) {
            continue;
        }

        seL4_Word target_page = (paddr - ut_start) >> 12u;
        if (g_ut[i].pages_used > target_page) {
            return seL4_InvalidArgument;
        }

        while (g_ut[i].pages_used < target_page) {
            seL4_Word dummy = ut_alloc_slot();
            if (dummy == seL4_CapNull) {
                return seL4_NotEnoughMemory;
            }
            seL4_Error skip_err = seL4_Untyped_Retype(
                g_ut[i].cap,
                (seL4_Word)seL4_ARM_SmallPageObject,
                0u,
                seL4_CapInitThreadCNode, 0u, 0u,
                dummy, 1u
            );
            if (skip_err != seL4_NoError) {
                return skip_err;
            }
            g_ut[i].pages_used++;
        }

        if ((g_ut[i].pages_used & (object_pages - 1u)) != 0u) {
            return seL4_InvalidArgument;
        }

        seL4_Word slot = ut_alloc_slot();
        if (slot == seL4_CapNull) {
            return seL4_NotEnoughMemory;
        }

        seL4_Error err = seL4_Untyped_Retype(
            g_ut[i].cap,
            (seL4_Word)object_type,
            0u,
            seL4_CapInitThreadCNode,
            0u,
            0u,
            slot,
            1u
        );
        if (err != seL4_NoError) {
            return err;
        }

        g_ut[i].pages_used += object_pages;
        *cap_out = (seL4_CPtr)slot;
        return seL4_NoError;
    }

    return seL4_InvalidArgument;
}

seL4_Error ut_alloc_cap(uint32_t   type,
                         uint32_t   size_bits,
                         seL4_CPtr *cap_out)
{
    seL4_Word slot = ut_alloc_slot();
    if (slot == seL4_CapNull) {
        *cap_out = seL4_CapNull;
        return seL4_NotEnoughMemory;
    }

    seL4_Error err = ut_alloc(type, size_bits,
                               seL4_CapInitThreadCNode,
                               slot,
                               64u /* dest_depth: root task CNode is 64-bit indexed */);
    if (err != seL4_NoError) {
        /* Slot is wasted; seL4 doesn't allow returning slots to bi->empty */
        *cap_out = seL4_CapNull;
        return err;
    }

    *cap_out = (seL4_CPtr)slot;
    return seL4_NoError;
}

seL4_Error ut_alloc_device_frame(seL4_Word paddr,
                                  seL4_CPtr pd_cnode,
                                  seL4_Word target_slot)
{
    for (uint32_t i = 0u; i < g_dev_ut_count; i++) {
        seL4_Word ut_start = g_dev_ut[i].paddr;
        seL4_Word ut_end   = ut_start + (1UL << g_dev_ut[i].size_bits);
        if (paddr < ut_start || paddr >= ut_end) {
            continue;
        }
        /*
         * Retype this device untyped as a 4K page frame directly into the
         * PD's CNode.  The 64-bit node_depth traversal resolves pd_cnode
         * (a slot in the root task CNode) to get the PD CNode cap, then
         * places the new frame cap at target_slot within that PD CNode.
         */
        return seL4_Untyped_Retype(
            g_dev_ut[i].cap,
            (seL4_Word)seL4_ARM_SmallPageObject,
            0u,                         /* size_bits: ignored for fixed-size page */
            seL4_CapInitThreadCNode,    /* root: root task CNode for traversal    */
            (seL4_Word)pd_cnode,        /* node_index: PD CNode slot in root      */
            64u,                        /* node_depth: 64-bit path into pd_cnode  */
            target_slot,                /* node_offset: slot in PD CNode          */
            1u                          /* num_objects                            */
        );
    }
    return seL4_InvalidArgument;
}

/* Retain aligned child device untypeds for the skipped range. They stay in
 * root's CSpace: deleting all children would reset the kernel watermark.
 * Binary decomposition takes at most twice the word width, not one cap per
 * page, and never grants or maps the skipped address space to a driver. */
static seL4_Error device_advance(dev_ut_entry_t *entry, seL4_Word target_page)
{
    if (entry->pages_used > target_page) {
        return seL4_InvalidArgument;
    }
    while (entry->pages_used < target_page) {
        seL4_Word remaining = target_page - entry->pages_used;
        seL4_Word pages = 1u;
        uint32_t bits = 12u;
        while (pages <= remaining / 2u &&
               (entry->pages_used & ((pages << 1u) - 1u)) == 0u) {
            pages <<= 1u;
            bits++;
        }
        seL4_Word slot = ut_alloc_slot();
        if (slot == seL4_CapNull) {
            return seL4_NotEnoughMemory;
        }
        seL4_Error err = seL4_Untyped_Retype(
            entry->cap, seL4_UntypedObject, bits,
            seL4_CapInitThreadCNode, 0u, 0u, slot, 1u);
        if (err != seL4_NoError) {
            return err;
        }
        entry->pages_used += pages;
    }
    return seL4_NoError;
}

seL4_Error ut_alloc_device_cap_typed(seL4_Word paddr,
                                      uint32_t  object_type,
                                      uint8_t   page_bits,
                                      seL4_CPtr *cap_out)
{
    if (!cap_out) {
        return seL4_InvalidArgument;
    }
    *cap_out = seL4_CapNull;

    if (page_bits < 12u || page_bits >= (sizeof(seL4_Word) * 8u)) {
        return seL4_InvalidArgument;
    }

    seL4_Word object_bytes = (seL4_Word)1u << page_bits;
    seL4_Word object_pages = object_bytes >> 12u;
    if ((paddr & (object_bytes - 1u)) != 0u) {
        return seL4_InvalidArgument;
    }

    for (uint32_t i = 0u; i < g_dev_ut_count; i++) {
        seL4_Word ut_start = g_dev_ut[i].paddr;
        seL4_Word ut_end   = ut_start + ((seL4_Word)1u << g_dev_ut[i].size_bits);
        if (paddr < ut_start || paddr + object_bytes > ut_end) {
            continue;
        }

        seL4_Word target_page = (paddr - ut_start) >> 12u;
        if (g_dev_ut[i].pages_used > target_page) {
            return seL4_InvalidArgument;
        }

        seL4_Error skip_err = device_advance(&g_dev_ut[i], target_page);
        if (skip_err != seL4_NoError) {
            return skip_err;
        }

        if ((g_dev_ut[i].pages_used & (object_pages - 1u)) != 0u) {
            return seL4_InvalidArgument;
        }

        seL4_Word slot = ut_alloc_slot();
        if (slot == seL4_CapNull) {
            return seL4_NotEnoughMemory;
        }

        seL4_Error err = seL4_Untyped_Retype(
            g_dev_ut[i].cap,
            (seL4_Word)object_type,
            0u,                         /* size_bits: fixed page object */
            seL4_CapInitThreadCNode,    /* root: root task CNode, direct target  */
            0u,                         /* node_index: no CSpace traversal       */
            0u,                         /* node_depth: 0 -> root CNode is target  */
            slot,                       /* node_offset: slot in root task CNode  */
            1u                          /* num_objects                           */
        );
        if (err != seL4_NoError) {
            return err;
        }

        g_dev_ut[i].pages_used += object_pages;
        *cap_out = (seL4_CPtr)slot;
        return seL4_NoError;
    }

    return seL4_InvalidArgument;
}

seL4_Error ut_alloc_device_cap(seL4_Word paddr, seL4_CPtr *cap_out)
{
    seL4_Word slot = ut_alloc_slot();
    if (slot == seL4_CapNull) {
        *cap_out = seL4_CapNull;
        return seL4_NotEnoughMemory;
    }

    for (uint32_t i = 0u; i < g_dev_ut_count; i++) {
        seL4_Word ut_start = g_dev_ut[i].paddr;
        seL4_Word ut_end   = ut_start + (1UL << g_dev_ut[i].size_bits);
        if (paddr < ut_start || paddr >= ut_end) {
            continue;
        }

        seL4_Word target_page = (paddr - ut_start) >> 12u; /* 4 KB pages from base */
        if (g_dev_ut[i].pages_used > target_page) {
            *cap_out = seL4_CapNull;
            return seL4_InvalidArgument;
        }
        seL4_Error skip_err = device_advance(&g_dev_ut[i], target_page);
        if (skip_err != seL4_NoError) {
            *cap_out = seL4_CapNull;
            return skip_err;
        }

        seL4_Error err = seL4_Untyped_Retype(
            g_dev_ut[i].cap,
            (seL4_Word)seL4_ARM_SmallPageObject,
            0u,                         /* size_bits: fixed 4 KB page */
            seL4_CapInitThreadCNode,    /* root: root task CNode, direct target  */
            0u,                         /* node_index: no CSpace traversal       */
            0u,                         /* node_depth: 0 → root CNode is target  */
            slot,                       /* node_offset: slot in root task CNode  */
            1u                          /* num_objects                           */
        );
        if (err != seL4_NoError) {
            *cap_out = seL4_CapNull;
            return err;
        }
        g_dev_ut[i].pages_used++;
        *cap_out = (seL4_CPtr)slot;
        return seL4_NoError;
    }
    *cap_out = seL4_CapNull;
    return seL4_InvalidArgument;
}
