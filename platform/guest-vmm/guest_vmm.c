/*
 * agentOS profile-driven Virtual Machine Monitor
 *
 * Boots a profile-selected guest inside agentOS using libvmm on seL4.
 * Kernel format, placement, lifecycle identity, devices, and boot arguments
 * come from the compiled guest profile rather than a guest personality.
 *
 * Based on au-ts/libvmm examples/simple, extended with agentOS IPC.
 *
 * guest_contract.h compliance (Phase 3d):
 *   This VMM implements the agentOS guest binding protocol defined in
 *   guest_contract.h.  All device I/O is mediated through ring-0 service
 *   PDs (serial_pd, net_pd, block_pd) via MSG_GUEST_BIND_DEVICE.  The
 *   guest may NOT map or access physical hardware capabilities directly.
 *
 * Architecture support:
 *   ARCH_AARCH64 — full libvmm implementation (EL2 hypervisor, vGIC)
 *                  UART owned by serial_pd; guest access emulated via IPC
 *   ARCH_X86_64  — stub: libvmm x86_64 support not yet available;
 *                  compliance skeleton present (CPL3 enforcement required)
 *
 * Copyright 2026 agentOS Project (BSD-2-Clause)
 */

#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#include "sel4_boot.h"
#include "sel4_ipc.h"
#include "contracts/blk_virt_contract.h"
#include "contracts/net_virt_contract.h"

/* Stub builds do not link the full VMM diagnostics adapter. */
#if defined(ARCH_X86_64) || defined(__riscv) || defined(GUEST_VMM_NATIVE_STUB)
#include "agentos.h"
#endif

/* ─── x86_64 stub ──────────────────────────────────────────────────────────
 *
 * libvmm does not yet provide x86_64 VMM support. This stub satisfies the
 * linker so guest_vmm.elf can be included in x86_64 images. The PD starts,
 * logs that VMM is not available, then loops passively.
 *
 * Set GUEST_VMM_X86_STUB=1 so downstream code can detect the stub at
 * compile time.
 *
 * guest_contract.h compliance skeleton (x86_64):
 *   The contract headers are included here to ensure type-correctness.
 *   When libvmm gains x86_64 VMX support, the implementation MUST:
 *
 *   CPL3 Enforcement:
 *     Guest vCPUs operate in VMX non-root mode with EPT active.
 *     The guest kernel executes at guest CPL 0 (non-root) — it MUST NOT
 *     reach host CPL 0.  VMEXITs must be handled for: CPUID, MSR R/W,
 *     I/O port access, EPT violations, and all MMIO accesses.  Physical
 *     devices (UART, NIC, disk) are accessible only via service PDs
 *     through MSG_GUEST_BIND_DEVICE; direct device MMIO passthrough to
 *     the guest is prohibited.
 *
 *   Binding Protocol (guest_contract.h §3.1):
 *     1. MSG_VMM_REGISTER on VMM_KERNEL_CH to obtain vmm_token.
 *     2. MSG_SERIAL_OPEN on SERIAL_PD_CH → serial_client_slot.
 *     3. MSG_GUEST_BIND_DEVICE(GUEST_DEV_SERIAL, serial_client_slot) →
 *        guest_caps.serial_token.
 *     4. Publish guest_ready_event_t via MSG_EVENTBUS_PUBLISH_BATCH.
 */
#ifdef ARCH_X86_64

#include "contracts/vmm_contract.h"
#include "contracts/guest_contract.h"
#include "contracts/guest_execution_caps.h"

#define GUEST_VMM_X86_STUB 1

/* Compliance type-check: binding state that the full impl must populate */
static struct vmm_register_req  _stub_vmm_reg   __attribute__((unused));
static struct guest_bind_req    _stub_bind_req   __attribute__((unused));
static guest_capabilities_t     _stub_caps       __attribute__((unused));

/* Maximum VM slots tracked by this VMM instance */
#define VMM_MAX_SLOTS  4

/* Per-slot affinity mask (stored; enforcement deferred to AArch64 full impl) */
static uint32_t vmm_affinity[VMM_MAX_SLOTS];

/* ── vmm_set_affinity — store host-CPU affinity for a guest VCPU ─────────
 *
 * On x86_64 (stub mode) we store the mask in vmm_affinity[] so callers
 * can call this API now.  Enforcement via seL4_TCB_SetAffinity is done in
 * the AArch64 full implementation below.
 *
 * @param slot_id  guest slot index (0..VMM_MAX_SLOTS-1)
 * @param cpu_mask bitmask of allowed host CPUs
 * @returns 0 on success, -1 if slot_id out of range
 */
int vmm_set_affinity(uint8_t slot_id, uint32_t cpu_mask)
{
    if (slot_id >= VMM_MAX_SLOTS) return -1;
    vmm_affinity[slot_id] = cpu_mask;
    sel4_dbg_puts("[guest_vmm] x86_64 stub: vmm_set_affinity stored\n");
    return 0;
}

/* ── vmm_inject_irq — stub for virtio IRQ injection ─────────────────────
 *
 * Logs the injection request.  The AArch64 full implementation calls
 * virq_inject() from libvmm.  On x86_64 this is a no-op stub.
 *
 * @param slot_id  guest slot index
 * @param irq_num  virtual IRQ number to inject
 * @returns 0 (always succeeds in stub)
 */
int vmm_inject_irq(uint8_t slot_id, uint32_t irq_num)
{
    (void)slot_id;
    (void)irq_num;
    sel4_dbg_puts("[guest_vmm] x86_64 stub: vmm_inject_irq (no-op)\n");
    return 0;
}

static void guest_vmm_x86_init(void)
{
    for (uint8_t i = 0; i < VMM_MAX_SLOTS; i++)
        vmm_affinity[i] = 0xFFFFFFFFu;  /* any core */

    sel4_dbg_puts("[guest_vmm] x86_64: libvmm VMM support not yet implemented.\n");
    sel4_dbg_puts("[guest_vmm] x86_64: PD running as passive stub.\n");
}

void guest_vmm_main(seL4_CPtr ep, seL4_CPtr ns_ep)
{
    (void)ns_ep;
    guest_vmm_x86_init();
    /* Passive stub — just spin; root task handles any faults. */
    seL4_Word badge;
    while (1) seL4_Wait(ep, &badge);
}

void pd_main(seL4_CPtr my_ep, seL4_CPtr ns_ep)
{
    guest_vmm_main(my_ep, ns_ep);
}

#endif /* ARCH_X86_64 */

/* ─── RISC-V 64 process-in-PD VMM ──────────────────────────────────────────
 *
 * On RISC-V without the H-extension (hypervisor mode), a payload runs as a seL4
 * PD at U-mode.  The VMM:
 *
 *   1. Checks for an embedded guest kernel (linked via package_guest_images.S
 *      as _guest_kernel_image / _guest_kernel_image_end weak symbols).
 *   2. Builds a minimal FDT into a local static buffer describing one HART,
 *      256 MB RAM at 0x80000000, PLIC, virtio-mmio[0] (net, IRQ 1) and
 *      virtio-mmio[1] (blk, IRQ 2), and a /chosen bootargs node.
 *   3. Copies the kernel image to GUEST_IMAGE_BASE (requires root task to have
 *      mapped the guest RAM region into this PD's VSpace).
 *   4. Sets a0 = hart_id (0), a1 = FDT VA, and jumps to GUEST_IMAGE_BASE.
 *
 * NOTE: Full kernel boot requires the H-extension for S-mode guest isolation.
 * Without it this path boots bare-metal RISC-V programs only.  The FDT is
 * built correctly for future use; the jump path is enabled when the kernel
 * image weak symbol is provided by xtask gen-image.
 *
 * Guest kernel faults (SBI ecalls → seL4_Fault_UnknownSyscall) are fielded
 * by fault_handler.elf which handles SBI_EXT_LEGACY_CONSOLE_PUTCHAR and
 * SBI_EXT_TIME; all other SBI calls return -1.
 */
#if defined(__riscv) && !defined(ARCH_AARCH64) && !defined(ARCH_X86_64)

#include "fdt_builder.h"

/* Guest memory layout (must match FDT and kernel config) */
#define GUEST_IMAGE_BASE  0x80200000UL  /* flat Image entry point           */
#define GUEST_RAM_BASE    0x80000000UL
#define GUEST_RAM_SIZE    0x10000000UL  /* 256 MB — DTB placed at 240 MB    */

/* QEMU virt RISC-V peripheral addresses */
#define PLIC_BASE         0x0c000000UL
#define PLIC_SIZE         0x00600000UL
#define VIRTIO_NET_BASE   0x10001000UL  /* slot 0: virtio-net  */
#define VIRTIO_BLK_BASE   0x10002000UL  /* slot 1: virtio-blk  */
#define VIRTIO_MMIO_SIZE  0x00001000UL
#define VIRTIO_NET_IRQ    1u
#define VIRTIO_BLK_IRQ    2u

/*
 * Guest kernel image linked by package_guest_images.S.  Weak so guest_vmm.elf
 * links without an embedded kernel; _guest_kernel_image == NULL in that case.
 */
extern char _guest_kernel_image[]     __attribute__((weak));
extern char _guest_kernel_image_end[] __attribute__((weak));

/* Static FDT buffer — always in the PD's writable data segment. */
static uint8_t s_fdt_buf[4096] __attribute__((aligned(8)));

/* ── FDT builder ─────────────────────────────────────────────────────────── */

static size_t build_guest_fdt(void)
{
    fdt_ctx_t ctx;
    fdt_init(&ctx, s_fdt_buf, sizeof(s_fdt_buf));

    /* Root */
    fdt_begin_node(&ctx, "");
    fdt_prop_u32(&ctx, "#address-cells", 2u);
    fdt_prop_u32(&ctx, "#size-cells",    2u);
    fdt_prop_string(&ctx, "compatible",  "riscv-virtio");
    fdt_prop_string(&ctx, "model",       "riscv-virtio,qemu");

    /* /cpus */
    fdt_begin_node(&ctx, "cpus");
    fdt_prop_u32(&ctx, "#address-cells",    1u);
    fdt_prop_u32(&ctx, "#size-cells",       0u);
    fdt_prop_u32(&ctx, "timebase-frequency", 10000000u);  /* 10 MHz */

    fdt_begin_node(&ctx, "cpu@0");
    fdt_prop_string(&ctx, "device_type", "cpu");
    fdt_prop_string(&ctx, "compatible",  "riscv");
    fdt_prop_string(&ctx, "riscv,isa",   "rv64imafdc");
    fdt_prop_string(&ctx, "mmu-type",    "riscv,sv48");
    fdt_prop_u32(&ctx, "reg",            0u);
    fdt_prop_string(&ctx, "status",      "okay");

    /* INTC — local interrupt controller for this hart (phandle 1) */
    fdt_begin_node(&ctx, "interrupt-controller");
    fdt_prop_u32(&ctx, "#interrupt-cells", 1u);
    fdt_prop_string(&ctx, "compatible",    "riscv,cpu-intc");
    fdt_prop_u32_array(&ctx, "interrupt-controller", NULL, 0u); /* boolean */
    fdt_prop_u32(&ctx, "phandle",          1u);
    fdt_end_node(&ctx);  /* interrupt-controller */

    fdt_end_node(&ctx);  /* cpu@0 */
    fdt_end_node(&ctx);  /* cpus */

    /* /memory@80000000 */
    fdt_begin_node(&ctx, "memory@80000000");
    fdt_prop_string(&ctx, "device_type", "memory");
    fdt_prop_reg64(&ctx, GUEST_RAM_BASE, GUEST_RAM_SIZE);
    fdt_end_node(&ctx);

    /* /soc — simple-bus with identity ranges */
    fdt_begin_node(&ctx, "soc");
    fdt_prop_u32(&ctx, "#address-cells", 2u);
    fdt_prop_u32(&ctx, "#size-cells",    2u);
    fdt_prop_u32(&ctx, "#interrupt-cells", 1u);
    fdt_prop_string(&ctx, "compatible",  "simple-bus");
    fdt_prop_u32_array(&ctx, "ranges",   NULL, 0u);  /* identity mapping */

    /* PLIC (phandle 2) */
    fdt_begin_node(&ctx, "plic@c000000");
    fdt_prop_string(&ctx, "compatible",   "sifive,plic-1.0.0");
    fdt_prop_u32(&ctx, "#interrupt-cells", 1u);
    fdt_prop_u32(&ctx, "#address-cells",   0u);
    fdt_prop_u32_array(&ctx, "interrupt-controller", NULL, 0u); /* boolean */
    fdt_prop_reg64(&ctx, PLIC_BASE, PLIC_SIZE);
    fdt_prop_u32(&ctx, "riscv,ndev",      31u);
    /* interrupts-extended: hart 0 M-EI (11) and S-EI (9) via phandle 1 */
    {
        uint32_t ix[4] = { 1u, 11u, 1u, 9u };
        fdt_prop_u32_array(&ctx, "interrupts-extended", ix, 4u);
    }
    fdt_prop_u32(&ctx, "phandle",         2u);
    fdt_end_node(&ctx);  /* plic */

    /* virtio-net (slot 0, IRQ 1) */
    fdt_begin_node(&ctx, "virtio_mmio@10001000");
    fdt_prop_string(&ctx, "compatible",   "virtio,mmio");
    fdt_prop_reg64(&ctx, VIRTIO_NET_BASE, VIRTIO_MMIO_SIZE);
    {
        uint32_t irq = VIRTIO_NET_IRQ;
        fdt_prop_u32_array(&ctx, "interrupts", &irq, 1u);
    }
    fdt_prop_u32(&ctx, "interrupt-parent", 2u);
    fdt_end_node(&ctx);

    /* virtio-blk (slot 1, IRQ 2) */
    fdt_begin_node(&ctx, "virtio_mmio@10002000");
    fdt_prop_string(&ctx, "compatible",   "virtio,mmio");
    fdt_prop_reg64(&ctx, VIRTIO_BLK_BASE, VIRTIO_MMIO_SIZE);
    {
        uint32_t irq = VIRTIO_BLK_IRQ;
        fdt_prop_u32_array(&ctx, "interrupts", &irq, 1u);
    }
    fdt_prop_u32(&ctx, "interrupt-parent", 2u);
    fdt_end_node(&ctx);

    fdt_end_node(&ctx);  /* soc */

    /* /chosen */
    fdt_begin_node(&ctx, "chosen");
    fdt_prop_string(&ctx, "bootargs",
                    "console=hvc0 root=/dev/vda rw earlycon=sbi loglevel=8");
    fdt_end_node(&ctx);

    fdt_end_node(&ctx);  /* root */

    return fdt_finish(&ctx);
}

/* ── Kernel entry jump ───────────────────────────────────────────────────── */

/*
 * jump_to_kernel — transfer control to a RISC-V flat Image.
 *
 * RISC-V boot ABI (OpenSBI spec §3.1):
 *   a0 = hart_id (physical hart index)
 *   a1 = FDT physical (or virtual) address
 *   All other registers are caller-saved and will be clobbered by the kernel.
 *
 * jalr x0, 0(t0) — unconditional jump with no return address saved.
 */
static void __attribute__((noreturn))
jump_to_kernel(unsigned long entry, unsigned long hart_id, unsigned long dtb_va)
{
    register unsigned long a0 __asm__("a0") = hart_id;
    register unsigned long a1 __asm__("a1") = dtb_va;
    register unsigned long t0 __asm__("t0") = entry;
    __asm__ volatile (
        "jalr zero, 0(%0)"
        :
        : "r"(t0), "r"(a0), "r"(a1)
        : "memory"
    );
    __builtin_unreachable();
}

/* ── Main entry ──────────────────────────────────────────────────────────── */

void guest_vmm_main(seL4_CPtr ep, seL4_CPtr ns_ep)
{
    (void)ns_ep;

    sel4_dbg_puts("[guest_vmm] RISC-V: process-in-PD VMM starting.\n");

    /* ── Build FDT ─────────────────────────────────────────────────────── */
    size_t fdt_sz = build_guest_fdt();
    if (fdt_sz == 0u) {
        sel4_dbg_puts("[guest_vmm] RISC-V: FDT build FAILED (buffer overflow).\n");
        while (1) { seL4_Word b; seL4_Wait(ep, &b); }
    }
    sel4_dbg_puts("[guest_vmm] RISC-V: FDT built OK.\n");

    /* ── Check for embedded kernel ─────────────────────────────────────── */
    if (!_guest_kernel_image || (_guest_kernel_image == _guest_kernel_image_end)) {
        sel4_dbg_puts("[guest_vmm] RISC-V: no guest kernel linked"
                      " (xtask gen-image step required).\n");
        sel4_dbg_puts("[guest_vmm] RISC-V: running as passive stub.\n");
        while (1) { seL4_Word b; seL4_Wait(ep, &b); }
    }

    size_t ksize = (size_t)(_guest_kernel_image_end - _guest_kernel_image);

    /* ── Copy kernel to GUEST_IMAGE_BASE ───────────────────────────────── */
    /* Root task must have mapped 256 MB of guest RAM into this PD's VSpace
     * at GUEST_IMAGE_BASE for this write to succeed.  Without that mapping
     * the copy faults, caught by fault_handler.elf. */
    {
        uint8_t       *dst = (uint8_t *)GUEST_IMAGE_BASE;
        const uint8_t *src = (const uint8_t *)_guest_kernel_image;
        for (size_t i = 0u; i < ksize; i++) dst[i] = src[i];
    }
    sel4_dbg_puts("[guest_vmm] RISC-V: kernel copied to 0x80200000.\n");

    /* ── Jump to kernel ─────────────────────────────────────────────────── */
    /* Pass the VA of the local FDT buffer as a1.  In the process-in-PD model
     * VA == PA only if seL4 identity-maps the VSpace; otherwise the kernel
     * will need to translate the DTB address through its own page tables. */
    sel4_dbg_puts("[guest_vmm] RISC-V: jumping to kernel entry.\n");
    jump_to_kernel(GUEST_IMAGE_BASE, 0UL, (unsigned long)s_fdt_buf);
}

void pd_main(seL4_CPtr my_ep, seL4_CPtr ns_ep)
{
    guest_vmm_main(my_ep, ns_ep);
}

#endif /* __riscv */

/* ─── AArch64 native hardware stub ─────────────────────────────────────────
 *
 * Used when BOARD_NATIVE=1 on AArch64 (e.g., Raspberry Pi 5).  libvmm
 * is not used here because it hard-codes QEMU virt GIC addresses that are
 * incompatible with real hardware.  This stub allows the native board
 * system file to reference guest_vmm.elf while VM management is in early
 * bring-up.  A production implementation would configure libvmm with the
 * board's actual GIC/UART addresses.
 */
#ifdef GUEST_VMM_NATIVE_STUB

void guest_vmm_main(seL4_CPtr ep, seL4_CPtr ns_ep)
{
    (void)ns_ep;
    sel4_dbg_puts("[guest_vmm] native AArch64 stub: VMM not yet configured for real hardware.\n");
    sel4_dbg_puts("[guest_vmm] native stub: Use console_shell to manage VMs via controller.\n");
    seL4_Word badge;
    while (1) seL4_Wait(ep, &badge);
}

void pd_main(seL4_CPtr my_ep, seL4_CPtr ns_ep) { guest_vmm_main(my_ep, ns_ep); }

#endif /* GUEST_VMM_NATIVE_STUB */

/* ─── AArch64 full implementation ──────────────────────────────────────────
 *
 * Uses au-ts/libvmm to boot a profile-selected guest at EL1 under seL4 EL2.
 * Compiled by vmm.mk which passes -DARCH_AARCH64 and links libvmm.a.
 */
#if defined(ARCH_AARCH64) && !defined(GUEST_VMM_NATIVE_STUB)

#include <stdio.h>
#include <libvmm/libvmm.h>
#include <libvmm/vmm_caps.h>   /* vmm_register_vcpu                           */
#include <libvmm/arch/aarch64/vgic/vgic.h>
#include <platform/guest_boot.h>
#include <platform/arm_vtimer.h>
#include <platform/guest_memory_layout.h>
#include <platform/guest_profile.h>
#include <platform/guest_vmm_loop.h>
#include <platform/guest_vmm_runtime.h>
#include <platform/guest_teardown.h>
#include <platform/arm_recreate.h>
#include <platform/guest_execution.h>
#include <platform/guest_paging.h>
#include <platform/net_rebind.h>
#include <platform/blk_rebind.h>
#include <platform/serial_rebind.h>
#include "contracts/guest_ram_caps.h"
#include "contracts/guest_queue_caps.h"
#include "contracts/guest_graphics_caps.h"
#include <platform/vmm_virtio_net.h>
#include <platform/net_layout.h>
#include <platform/vmm_virtio_blk.h>
#include <platform/vmm_virtio_console.h>
#ifdef AGENTOS_GUEST_GRAPHICS
#include <platform/vmm_virtio_gpu.h>
#include <platform/framebuffer_rebind_client.h>
#endif
#ifdef AGENTOS_GUEST_INPUT
#include <platform/vmm_virtio_input.h>
#include <platform/input.h>
#include <platform/input_rebind.h>
#endif

#ifndef AGENTOS_GUEST_INITRD_TOTAL_BYTES
#define AGENTOS_GUEST_INITRD_TOTAL_BYTES UINT64_C(0)
#endif
#include <contracts/net-service/interface.h>
#include "gpu_shmem.h"
#include "contracts/cc_contract.h"
#include "contracts/guest_contract.h"
#include "sel4_boot.h"    /* seL4_IRQHandler_Ack, seL4_CPtr               */
#include "sel4_ipc.h"     /* sel4_call, sel4_msg_t                        */
#include "sel4_client.h"  /* sel4_client_t, sel4_client_call              */
#include "serial_log.h"   /* non-driver diagnostics through serial_pd      */
#include "contracts/guest_execution_caps.h"

/* Raw agentOS CNode layout constants.
 *
 * The root task gives hardware IRQ handler caps to every PD at
 * PD_IRQHANDLER_SLOT_BASE + irq_index (see system_desc.h/main.c).
 *
 * VMM_TCB/VCPU slots intentionally keep the old Microkit offsets because
 * they are high enough to avoid service caps and IRQ caps in guest_vmm's
 * CNode, while letting libvmm keep a simple fixed-cap model.
 */
#define AGENTOS_IRQ_CAP_BASE     64u
#define AGENTOS_VMM_TCB_CAP_BASE AOS_GUEST_TCB_CAP_BASE
#define AGENTOS_VMM_VCPU_CAP_BASE AOS_GUEST_VCPU_CAP_BASE

/* ── Microkit shim ───────────────────────────────────────────────────────
 *
 * libvmm was designed as a Microkit library and references several Microkit
 * runtime symbols for debug output and channel state.  agentOS does not use
 * the Microkit runtime; we provide seL4-native equivalents here so that
 * libvmm.a links without libmicrokit.a.
 *
 * These are NOT Microkit: they are raw seL4 wrappers with the same ABI that
 * libvmm's LOG_VMM/virq code requires for debug output.
 */
char microkit_name[64] = "guest_vmm";
const char vmm_pd_name[] = "guest_vmm";     /* libvmm's LOG_VMM uses this */
seL4_Word microkit_irqs          = 0;        /* libvmm virq_passthrough_ack guard */
seL4_Word microkit_notifications = 0;        /* libvmm virq guard           */
/* Microkit runtime stubs — required by the Microkit tool's ELF validator.
 * agentOS guest_vmm does not use the Microkit runtime; these are zero-valued
 * placeholders that satisfy the image packer's symbol checks. */
__attribute__((used)) volatile int microkit_passive       = 0;
__attribute__((used)) seL4_Word    microkit_pps           = 0;
__attribute__((used)) seL4_Word    microkit_have_signal   = 0;
__attribute__((used)) seL4_Word    microkit_ioports       = 0;
__attribute__((used)) seL4_Word    microkit_signal_cap    = 0;
__attribute__((used)) seL4_Word    microkit_signal_msg    = 0;

/* Synchronous console diagnostics go through serial_pd. */
static serial_log_t g_vmm_log = {
    .ep = PD_CNODE_SLOT_SERIAL_EP,
};

#ifdef AGENTOS_RECEIVER_RING
#include <platform/log_ring.h>
static bool receiver_ring_active;
static bool receiver_ring_ready(void)
{
    const aos_log_config_t *config = (const void *)AOS_LOG_CONFIG_VA;
    const aos_log_ring_t *ring = (const void *)AOS_LOG_CLIENT_VA;
    return config->magic == AOS_LOG_CONFIG_MAGIC && config->version == AOS_LOG_VERSION &&
           config->role == AOS_LOG_CLIENT && config->slot < config->count &&
           config->count <= AOS_LOG_CLIENTS && config->clients[config->slot].enabled &&
           ring->magic == AOS_LOG_MAGIC;
}
#endif

void _putchar(char character)
{
#ifdef AGENTOS_RECEIVER_RING
    /* Single producer in the VMM fault loop. A full ring counts lost
     * writes. Never wait for a UART reply while holding a guest fault. */
    if (receiver_ring_active) {
        static char line[256];
        static unsigned used;
        line[used++] = character;
        if (character == '\n' || used == sizeof(line) - 1u) {
            line[used] = 0;
            aos_log_ring_write((aos_log_ring_t *)AOS_LOG_CLIENT_VA, line);
            used = 0;
            seL4_Signal(AOS_LOG_NOTIFY_CAP);
        }
        return;
    }
#endif
    serial_log_putc(&g_vmm_log, character);
}

void microkit_dbg_putc(char c) { serial_log_putc(&g_vmm_log, c); }

void microkit_dbg_puts(const char *s)
{
    serial_log_puts(&g_vmm_log, s);
}

void microkit_dbg_put32(uint32_t v)
{
    static const char hex[] = "0123456789abcdef";
    serial_log_putc(&g_vmm_log, '0');
    serial_log_putc(&g_vmm_log, 'x');
    for (int i = 28; i >= 0; i -= 4)
        serial_log_putc(&g_vmm_log, hex[(v >> i) & 0xfu]);
    serial_log_flush(&g_vmm_log);
}

/* seL4 IPC buffer pointer. Compiled with -D__thread= (TLS suppressed) so
 * this is a regular global matching libvmm.a (vmm_wrapper_template.mk).
 * guest_vmm_main() points it at the mapped page (0x10000000) before any
 * seL4 invocation that uses extra message registers. */
seL4_IPCBuffer *__sel4_ipc_buffer = NULL;

/* vmm_caps.c is not included in libvmm.a — define g_vmm_vcpus here.
 * Populated by vmm_register_vcpu() calls in init() before any libvmm use. */
vmm_vcpu_t g_vmm_vcpus[VMM_MAX_VCPUS];
#if defined(AGENTOS_GUEST_DUAL)
static uint32_t g_guest_state = GUEST_STATE_READY;
#else
static uint32_t g_guest_state = GUEST_STATE_RUNNING;
#endif

/* ── Caps resolved at init time ──────────────────────────────────────── */
static seL4_CPtr g_serial_ep        = PD_CNODE_SLOT_SERIAL_EP;
static seL4_CPtr g_controller_ntfn_cap = 0;

/* ── Per-slot affinity (AArch64) ─────────────────────────────────────── */

#ifndef VMM_MAX_SLOTS
#define VMM_MAX_SLOTS  4
#endif

/* Stored host-CPU affinity masks — one per VM slot.
 * Applied via seL4_TCB_SetAffinity when the vCPU is next scheduled. */
static uint32_t vmm_affinity[VMM_MAX_SLOTS];

/* ─── Guest Configuration ─────────────────────────────────────────────── */

/* ─── Channel IDs ────────────────────────────────────────────────────── */

/*
 * SERIAL_PD_CH replaces the former hardware UART IRQ channel (id=1).
 * serial_pd now owns PL011 IRQ 33 exclusively; guest_vmm reaches the
 * physical UART only via MSG_SERIAL_* IPC (guest_contract.h compliance).
 */
#define SERIAL_PD_CH            1   /* guest_vmm → serial_pd (PPC) */

/* IPC channel: controller <-> guest_vmm bridge */
#define CONTROLLER_CH           2

/* GPU shared memory notification channels (assigned when MR is mapped) */
#define GPU_SHMEM_NOTIFY_IN_CH  3   /* seL4 PD → guest_vmm: tensor ready */
#define GPU_SHMEM_NOTIFY_OUT_CH 4   /* guest_vmm → seL4 PD: result ready */

#define VMM_FAULT_BADGE_FLAG     (1ULL << 62)
#define GUEST_VTIMER_IRQ         27u
/* ─── Guest Image Symbols ────────────────────────────────────────────── */
/* These are linked in by package_guest_images.S */

extern char _guest_kernel_image[];
extern char _guest_kernel_image_end[];
extern char _guest_dtb_image[];
extern char _guest_dtb_image_end[];
extern char _guest_initrd_image[];
extern char _guest_initrd_image_end[];
extern char _guest_profile[];
extern char _guest_profile_end[];

static uint32_t guest_image_checksum(const void *data, size_t size)
{
    const uint8_t *bytes = (const uint8_t *)data;
    uint32_t hash = 2166136261u;
    for (size_t i = 0; i < size; i++) {
        hash = (hash ^ bytes[i]) * 16777619u;
    }
    return hash;
}

/* Microkit sets this to the start of guest_ram MR. */
uintptr_t guest_ram_vaddr;

/* ─── Vaddr variables (set by Microkit from manifest) ───────────────── */

/* Weak so guest_vmm compiles without gpu_tensor_buf when MR not mapped. */
uintptr_t gpu_tensor_buf_vaddr     __attribute__((weak));

/* ─── State ──────────────────────────────────────────────────────────── */

#include <platform/serial_endpoint.h>
#include "serial_virt_client.h"
static aos_serial_endpoint_t serial_endpoint;
static bool serial_attached;
static bool     guest_started      = false;
static bool guest_initializing = true;
static aos_guest_teardown_t guest_teardown;
static const aos_guest_profile_manifest_t *g_guest_profile;
static aos_guest_boot_plan_t g_guest_boot_plan;
static vcpu_time_state_t g_guest_time_state;
static bool     g_guest_startable  = false;
static uintptr_t g_guest_kernel_pc = 0u;
static bool     gpu_shmem_ready    = false;
static aos_arm_recreate_t reconstruction;
static bool reconstruction_active;
static bool reconstruction_pending;
static bool reconstruction_ready;
static bool guest_vmm_reset(void);
static void guest_vmm_reset_cleanup(void);

/* ─── Guest binding state (guest_contract.h compliance) ─────────────── */

static uint32_t vmm_token          = 0;  /* from MSG_VMM_REGISTER */
static uint32_t serial_client_slot = 0;  /* from MSG_SERIAL_OPEN */
static uint32_t guest_id           = 0;  /* from MSG_GUEST_CREATE */
static guest_capabilities_t guest_caps; /* cap tokens per bound device */

/* ─── Guest Binding Protocol (guest_contract.h §3.1) ────────────────── */

/*
 * guest_vmm_binding_init — complete the guest binding protocol before boot.
 *
 * Step 1: Register this VMM PD with the root-task (MSG_VMM_REGISTER).
 *         TODO: requires VMM_KERNEL_CH (CH_VMM_KERNEL=76) wired in manifest.
 *         Until wired, vmm_token stays 0 and VCPU/memory caps are unavailable.
 *
 * Step 2: Open the serial service PD (MSG_SERIAL_OPEN on SERIAL_PD_CH).
 *         serial_pd owns PL011 IRQ 33 exclusively; the guest never sees the
 *         physical device.  UART MMIO faults from the guest are handled in
 *         fault() below and proxied via MSG_SERIAL_WRITE/READ.
 *
 * Step 3: Bind serial to this guest (MSG_GUEST_BIND_DEVICE).
 *         TODO: requires a valid guest_id from MSG_GUEST_CREATE, which in turn
 *         requires vmm_token.  Stubbed until VMM_KERNEL_CH is wired.
 *
 * Step 4: Publish EVENT_GUEST_READY to EventBus.
 *         TODO: requires EVENTBUS_VMM_CH wired in manifest.
 */
static void guest_vmm_binding_init(void)
{
    /* ── Step 1: MSG_VMM_REGISTER (root-task) ────────────────────────────
     * TODO: Wire VMM_KERNEL_CH to the Microkit kernel endpoint.
     * struct vmm_register_req req = {
     *     .os_type    = g_guest_profile->control_type,
     *     .flags      = 0,
     *     .max_guests = 1,
     * };
     * reply = microkit_ppcall(CH_VMM_KERNEL,
     *                         microkit_msginfo_new(MSG_VMM_REGISTER, 0));
     * vmm_token = microkit_mr_get(1);
     */
    vmm_token = 0;
    LOG_VMM("binding: vmm_token=0 (VMM_KERNEL_CH not yet wired)\n");

    /* ── Step 2: MSG_SERIAL_OPEN (serial_pd) ─────────────────────────────
     * TODO: resolve g_serial_ep from nameserver (sel4_client_lookup not yet wired).
     * Until wired, g_serial_ep remains 0 and serial binding is skipped.
     */
    if (g_serial_ep) {
        /* Placeholder — g_serial_ep is always 0 until nameserver lookup is wired */
        LOG_VMM_ERR("binding: MSG_SERIAL_OPEN (TODO: implement nameserver lookup)\n");
    } else {
        LOG_VMM_ERR("binding: serial_ep not resolved (nameserver not ready)\n");
    }

    /* ── Step 3: MSG_GUEST_BIND_DEVICE (serial) ──────────────────────────
     * TODO: Requires guest_id from MSG_GUEST_CREATE (needs vmm_token).
     * struct guest_bind_device_req bind = {
     *     .guest_id   = guest_id,
     *     .dev_type   = GUEST_DEV_SERIAL,
     *     .dev_handle = serial_client_slot,
     * };
     * ... → guest_caps.serial_token
     */
    guest_id = 0;
    guest_caps.serial_token = GUEST_CAP_TOKEN_INVALID;
    LOG_VMM("binding: guest_id=0 (MSG_GUEST_CREATE not yet wired)\n");

    /* ── Step 4: Publish EVENT_GUEST_READY ───────────────────────────────
     * TODO: Wire EVENTBUS_VMM_CH to event_bus in manifest.
     * guest_ready_event_t ev = {
     *     .os_type  = g_guest_profile->control_type,
     *     .guest_id = guest_id,
     *     .pd_id    = 0,
     *     .caps     = guest_caps,
     * };
     * microkit_ppcall(EVENTBUS_VMM_CH,
     *                 microkit_msginfo_new(MSG_EVENTBUS_PUBLISH_BATCH, ...));
     */
    LOG_VMM("binding: EVENT_GUEST_READY publish deferred (EVENTBUS_VMM_CH not wired)\n");
}

/* ─── PL011 UART MMIO Emulation ──────────────────────────────────────────
 *
 * A guest may use the PL011 address for bounded early console output. The DT
 * disables the device and console=hvc0 selects virtio-console for login.
 * These virtual registers are not backed by a physical device capability.
 */
#define PL011_BASE   0x9000000UL
#define PL011_SIZE   0x1000UL
#define PL011_DR     0x00u
#define PL011_RSR_ECR 0x04u
#define PL011_FR     0x18u      /* Flag Register offset */
#define PL011_ILPR   0x20u
#define PL011_IBRD   0x24u
#define PL011_FBRD   0x28u
#define PL011_LCRH   0x2cu
#define PL011_CR     0x30u
#define PL011_IFLS   0x34u
#define PL011_IMSC   0x38u
#define PL011_RIS    0x3cu
#define PL011_MIS    0x40u
#define PL011_ICR    0x44u
#define PL011_DMACR  0x48u
#define PL011_FR_TXFE (1u << 7) /* TX FIFO empty */
#define PL011_FR_TXFF (1u << 5) /* TX FIFO full */
#define PL011_FR_RXFE (1u << 4) /* RX FIFO empty */
#define PL011_CR_TXE  (1u << 8)
#define PL011_CR_RXE  (1u << 9)
#define PL011_RXIS   (1u << 4)
#define PL011_TXIS   (1u << 5)
#define PL011_RTIS   (1u << 6)
#define PL011_UART_IRQ 33u
#define GUEST_CONSOLE_TX_RING_SIZE 8192u
#define GUEST_CONSOLE_RX_RING_SIZE 1024u

static uint8_t console_tx_ring[GUEST_CONSOLE_TX_RING_SIZE];
static uint32_t console_tx_head;
static uint32_t console_tx_tail;
static uint32_t console_tx_count;

static uint8_t console_rx_ring[GUEST_CONSOLE_RX_RING_SIZE];
static uint32_t console_rx_head;
static uint32_t console_rx_tail;
static uint32_t console_rx_count;

static uint32_t pl011_rsr_ecr;
static uint32_t pl011_ilpr;
static uint32_t pl011_ibrd;
static uint32_t pl011_fbrd;
static uint32_t pl011_lcrh;
static uint32_t pl011_cr = PL011_CR_TXE | PL011_CR_RXE;
static uint32_t pl011_ifls = 0x12u;
static uint32_t pl011_imsc;
static uint32_t pl011_dmacr;

static void pl011_irq_ack(size_t vcpu_id, int irq, void *cookie)
{
    (void)vcpu_id;
    (void)irq;
    (void)cookie;
}

static void console_tx_push(uint8_t byte)
{
    if (console_tx_count == GUEST_CONSOLE_TX_RING_SIZE) {
        /* A guest ignoring TXFF may lose its new write, as with a hardware
         * FIFO. It cannot overwrite bytes already accepted for delivery. */
        return;
    }
    console_tx_ring[console_tx_head] = byte;
    console_tx_head = (console_tx_head + 1u) % GUEST_CONSOLE_TX_RING_SIZE;
    console_tx_count++;
}

static uint32_t console_tx_drain(uint8_t *dst, uint32_t max)
{
    uint32_t n = 0u;
    while (n < max && console_tx_count > 0u) {
        dst[n++] = console_tx_ring[console_tx_tail];
        console_tx_tail = (console_tx_tail + 1u) % GUEST_CONSOLE_TX_RING_SIZE;
        console_tx_count--;
    }
    return n;
}

static bool console_rx_push(uint8_t byte)
{
    if (console_rx_count == GUEST_CONSOLE_RX_RING_SIZE) return false;
    console_rx_ring[console_rx_head] = byte;
    console_rx_head = (console_rx_head + 1u) % GUEST_CONSOLE_RX_RING_SIZE;
    console_rx_count++;
    return true;
}

static bool console_rx_pop(uint8_t *byte)
{
    if (console_rx_count == 0u) return false;
    *byte = console_rx_ring[console_rx_tail];
    console_rx_tail = (console_rx_tail + 1u) % GUEST_CONSOLE_RX_RING_SIZE;
    console_rx_count--;
    return true;
}

static uint32_t pl011_pending_irqs(void)
{
    uint32_t pending = 0u;
    /* Model backpressure from the bounded output FIFO. Wake the guest tty
     * again when the shared-queue adapter has made room for more output. */
    if ((pl011_cr & PL011_CR_TXE) != 0u &&
        console_tx_count <= GUEST_CONSOLE_TX_RING_SIZE / 2u) {
        pending |= PL011_TXIS;
    }
    if (console_rx_count > 0u) {
        pending |= PL011_RXIS | PL011_RTIS;
    }
    return pending;
}

static void pl011_maybe_inject_irq(void)
{
    if (guest_started && g_guest_state == GUEST_STATE_RUNNING &&
        ((pl011_pending_irqs() & pl011_imsc) != 0u)) {
        (void)virq_inject(PL011_UART_IRQ);
    }
}

static void guest_console_write(uint8_t byte)
{
    /*
     * Guest console bytes belong to the per-guest virtual TTY drained by
     * CC-PD.  Do not mirror them synchronously to the physical PL011:
     * serial_pd owns that UART for bounded agentOS diagnostics, and coupling
     * guest printk throughput to a 115200-baud device can stall guest boot.
     */
    console_tx_push(byte);
}

static void pl011_store32(uint32_t *reg, size_t offset, uint64_t fsr,
                          uint32_t value)
{
    uint32_t mask = (uint32_t)fault_get_data_mask((uint64_t)offset, fsr);
    uint32_t shift = (uint32_t)((offset & 0x3u) * 8u);
    *reg = (*reg & ~mask) | ((value << shift) & mask);
}

static uint32_t pl011_read(size_t offset)
{
    switch (offset) {
    case PL011_DR: {
        uint8_t byte = 0u;
        (void)console_rx_pop(&byte);
        pl011_maybe_inject_irq();
        return byte;
    }
    case PL011_RSR_ECR:
        return pl011_rsr_ecr;
    case PL011_FR:
        return (console_tx_count == 0u ? PL011_FR_TXFE : 0u) |
               (console_tx_count == GUEST_CONSOLE_TX_RING_SIZE ? PL011_FR_TXFF : 0u) |
               (console_rx_count == 0u ? PL011_FR_RXFE : 0u);
    case PL011_ILPR:
        return pl011_ilpr;
    case PL011_IBRD:
        return pl011_ibrd;
    case PL011_FBRD:
        return pl011_fbrd;
    case PL011_LCRH:
        return pl011_lcrh;
    case PL011_CR:
        return pl011_cr;
    case PL011_IFLS:
        return pl011_ifls;
    case PL011_IMSC:
        return pl011_imsc;
    case PL011_RIS:
        return pl011_pending_irqs();
    case PL011_MIS:
        return pl011_pending_irqs() & pl011_imsc;
    case PL011_DMACR:
        return pl011_dmacr;
    case 0xfe0u:
        return 0x11u; /* UARTPeriphID0 */
    case 0xfe4u:
        return 0x10u; /* UARTPeriphID1 */
    case 0xfe8u:
        return 0x34u; /* UARTPeriphID2: PL011 r1p4 */
    case 0xfecu:
        return 0x00u; /* UARTPeriphID3 */
    case 0xff0u:
        return 0x0du; /* UARTPCellID0 */
    case 0xff4u:
        return 0xf0u; /* UARTPCellID1 */
    case 0xff8u:
        return 0x05u; /* UARTPCellID2 */
    case 0xffcu:
        return 0xb1u; /* UARTPCellID3 */
    default:
        return 0u;
    }
}

static bool pl011_fault_handler(size_t vcpu_id, size_t offset, size_t fsr,
                                seL4_UserContext *regs, void *data)
{
    (void)vcpu_id;
    (void)data;
    if (fault_is_read((uint64_t)fsr)) {
        fault_emulate_write(regs, (size_t)(PL011_BASE + offset),
                            (size_t)fsr, (size_t)pl011_read(offset));
    } else {
        if (offset == PL011_DR) {
            guest_console_write((uint8_t)(fault_get_data(regs, (uint64_t)fsr) & 0xffu));
            pl011_maybe_inject_irq();
        } else if (offset == PL011_RSR_ECR) {
            pl011_rsr_ecr = 0u;
        } else if (offset == PL011_ILPR) {
            pl011_store32(&pl011_ilpr, offset, (uint64_t)fsr,
                          (uint32_t)fault_get_data(regs, (uint64_t)fsr));
        } else if (offset == PL011_IBRD) {
            pl011_store32(&pl011_ibrd, offset, (uint64_t)fsr,
                          (uint32_t)fault_get_data(regs, (uint64_t)fsr));
        } else if (offset == PL011_FBRD) {
            pl011_store32(&pl011_fbrd, offset, (uint64_t)fsr,
                          (uint32_t)fault_get_data(regs, (uint64_t)fsr));
        } else if (offset == PL011_LCRH) {
            pl011_store32(&pl011_lcrh, offset, (uint64_t)fsr,
                          (uint32_t)fault_get_data(regs, (uint64_t)fsr));
        } else if (offset == PL011_CR) {
            pl011_store32(&pl011_cr, offset, (uint64_t)fsr,
                          (uint32_t)fault_get_data(regs, (uint64_t)fsr));
            pl011_maybe_inject_irq();
        } else if (offset == PL011_IFLS) {
            pl011_store32(&pl011_ifls, offset, (uint64_t)fsr,
                          (uint32_t)fault_get_data(regs, (uint64_t)fsr));
        } else if (offset == PL011_IMSC) {
            pl011_store32(&pl011_imsc, offset, (uint64_t)fsr,
                          (uint32_t)fault_get_data(regs, (uint64_t)fsr));
            pl011_maybe_inject_irq();
        } else if (offset == PL011_ICR) {
            pl011_maybe_inject_irq();
        } else if (offset == PL011_DMACR) {
            pl011_store32(&pl011_dmacr, offset, (uint64_t)fsr,
                          (uint32_t)fault_get_data(regs, (uint64_t)fsr));
        }
    }
    return true;
}

#ifdef AGENTOS_GUEST_FP_REUSE_TEST
#include "contracts/guest_export.h"
static uint64_t guest_counter_hz(void)
{
    uint64_t hz;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(hz));
    return hz;
}
#include "guest_fp.h"
#endif
static bool guest_vmm_start_guest(void)
{
    if (guest_started) {
        return true;
    }
    if (!g_guest_startable || g_guest_kernel_pc == 0u) {
        return false;
    }

    LOG_VMM("  Starting profile guest...\n");
    vcpu_reset(GUEST_BOOT_VCPU_ID);
#ifdef AGENTOS_GUEST_FP_REUSE_TEST
    if (!fp_check_generation(false)) {
        printf("[fp-reuse] fresh check failed\n");
        return false;
    }
#endif
    guest_start(g_guest_kernel_pc, g_guest_boot_plan.dtb_gpa,
                g_guest_boot_plan.initrd_gpa);
    guest_started = true;
    g_guest_state = GUEST_STATE_RUNNING;
    LOG_VMM("  Profile guest started successfully\n");
    return true;
}

static void guest_vmm_lifecycle_timer_snapshot(const char *phase)
{
    const seL4_Word ctl = vmm_vcpu_arm_read_reg(GUEST_BOOT_VCPU_ID, seL4_VCPUReg_CNTV_CTL);
    const seL4_Word cval = vmm_vcpu_arm_read_reg(GUEST_BOOT_VCPU_ID, seL4_VCPUReg_CNTV_CVAL);
    const seL4_Word offset = vmm_vcpu_arm_read_reg(GUEST_BOOT_VCPU_ID, seL4_VCPUReg_CNTVOFF);
    uint64_t physical;
    __asm__ volatile("isb; mrs %0, cntpct_el0" : "=r"(physical));
    /* One bounded snapshot per lifecycle transition, never a per-tick log.
     * Capture registers before serial IPC can reuse the thread's MRs. */
    printf("[guest lifecycle] profile=%u phase=%s ctl=0x%lx cval=0x%lx offset=0x%lx physical=0x%lx timer_pending=%u timer_inflight=%u net_pending=%u net_inflight=%u\n",
           (unsigned)g_guest_profile->control_type, phase,
           (unsigned long)ctl, (unsigned long)cval, (unsigned long)offset,
           (unsigned long)physical,
           (unsigned)vgic_irq_is_pending(GUEST_BOOT_VCPU_ID, GUEST_VTIMER_IRQ),
           (unsigned)vgic_irq_is_inflight(GUEST_BOOT_VCPU_ID, GUEST_VTIMER_IRQ),
           (unsigned)vgic_irq_is_pending(GUEST_BOOT_VCPU_ID, AOS_VIRTIO_NET_VIRQ),
           (unsigned)vgic_irq_is_inflight(GUEST_BOOT_VCPU_ID, AOS_VIRTIO_NET_VIRQ));
}

#ifdef AGENTOS_GUEST_EXPORT_TEST
#include "contracts/guest_export.h"
#include <libvmm/virtio/virtio.h>
#include <libvmm/virtio/mmio.h>
#include <libvmm/arch/aarch64/vgic/virq.h>
#include <libvmm/arch/aarch64/vgic/vgic_v2.h>
#ifndef GIC_V2
#error Guest export requires GICv2
#endif
extern vgic_t vgic;
#ifdef AGENTOS_GUEST_EXECUTE_TEST
/* Single VMM loop. Record changes after pumping, plus each network
 * notification and network maintenance exit, even if state is unchanged. */
static void record_net_exit(uint8_t reason)
{
    rx_trace_t *trace = (void *)EXPORT_DIST_VA;
    const virtio_device_t *dev = export_net();
    const vgic_vcpu_t *v = &vgic.vgic_vcpu[0];
    uint8_t slots = 0;
    for (unsigned i = 0; i < NUM_LIST_REGS; ++i)
        if (v->lr_shadow[i].virq == AOS_VIRTIO_NET_VIRQ) slots |= 1u << i;
    rx_sample_t sample = {
        .rx = dev->vqs[0].last_idx, .tx = dev->vqs[1].last_idx,
        .status = dev->regs.InterruptStatus, .slots = slots,
        .pending = vgic_irq_is_pending(0, AOS_VIRTIO_NET_VIRQ), .reason = reason,
    };
    uint32_t n = trace->count;
    if (n && n <= 255 && !reason) {
        const rx_sample_t *prev = &trace->samples[n - 1];
        if (prev->rx == sample.rx && prev->tx == sample.tx && prev->status == sample.status &&
            prev->slots == slots && prev->pending == sample.pending) return;
    }
    if (n >= 255) {
        if (trace->lost != UINT32_MAX) ++trace->lost;
        return;
    }
    __asm__ volatile("isb; mrs %0, cntpct_el0" : "=r"(sample.counter));
    trace->samples[n] = sample;
    __atomic_store_n(&trace->count, n + 1, __ATOMIC_RELEASE);
}
#endif
_Static_assert(GUEST_NUM_VCPUS == 1 && NUM_LIST_REGS == 4 && MAX_IRQ_QUEUE_LEN == 64 &&
               sizeof(struct gic_dist_map) == 4096, "unsupported interrupt profile");

static bool export_interrupts(guest_export_t *out)
{
    const vgic_vcpu_t *v = &vgic.vgic_vcpu[0];
    const struct irq_queue *q = &v->irq_queue;
    if (!vgic.registers || q->head >= MAX_IRQ_QUEUE_LEN || q->tail >= MAX_IRQ_QUEUE_LEN)
        return false;
    out->gic_version = 2;
    for (unsigned i = 0; i < NUM_LIST_REGS; ++i)
        out->list[i] = v->lr_shadow[i].virq + 1;
    out->queued = 0;
    memset(out->pending, 0, sizeof(out->pending));
    for (unsigned i = q->head; i != q->tail; i = IRQ_QUEUE_NEXT(i)) {
        if (!q->irqs[i] || q->irqs[i]->virq < 0 || q->irqs[i]->virq >= NUM_VIRQS)
            return false;
        out->pending[out->queued++] = q->irqs[i]->virq + 1;
    }
    __builtin_memcpy((void *)EXPORT_DIST_VA, vgic.registers, sizeof(struct gic_dist_map));
    return true;
}
/* Ready rings store VMM virtual addresses. Convert only complete ranges
 * within this profile's linear mapping. Reject unconfigured queues. */
static bool export_ring(uint64_t *gpa, const void *ptr, size_t bytes)
{
    uintptr_t off = (uintptr_t)ptr - guest_ram_vaddr;
    if (off >= g_guest_profile->ram_size ||
        bytes > g_guest_profile->ram_size - off) return false;
    *gpa = g_guest_profile->guest_gpa_base + off;
    return true;
}

/* Both callers validate alignment and RAM bounds before reading the
 * split-ring headers. Queue zero on net/console is receive-only. */
static bool ring_cut(const export_queue_t *q, bool rx)
{
    uintptr_t ram = guest_ram_vaddr;
    uint64_t base = g_guest_profile->guest_gpa_base;
    const uint16_t *avail = (const void *)(ram + (q->avail_gpa - base));
    const uint16_t *used = (const void *)(ram + (q->used_gpa - base));
    uint16_t posted = __atomic_load_n(avail + 1, __ATOMIC_ACQUIRE);
    uint16_t completed = __atomic_load_n(used + 1, __ATOMIC_ACQUIRE);
    return completed == q->last_idx &&
           (uint16_t)(posted - completed) <= (rx ? q->num : 0);
}

static bool export_device(export_device_t *out, const virtio_device_t *dev)
{
    if (!dev || !dev->vqs || !dev->num_vqs || dev->num_vqs > 2) return false;
    const virtio_device_regs_t *r = &dev->regs;
    *out = (export_device_t) {
        .id = r->DeviceID, .status = r->Status, .irq = dev->virq,
        .interrupt_status = r->InterruptStatus, .generation = r->ConfigGeneration,
        .queue_sel = r->QueueSel, .device_sel = r->DeviceFeaturesSel,
        .driver_sel = r->DriverFeaturesSel, .notify = r->QueueNotify,
        .features_ok = dev->features_happy, .count = dev->num_vqs,
    };
    for (unsigned i = 0; i < dev->num_vqs; i++) {
        const virtio_queue_handler_t *q = &dev->vqs[i];
        export_queue_t *ring = &out->queues[i];
        unsigned n = q->virtq.num;
        if (!q->ready || !n || n > QUEUE_SIZE || (n & (n - 1)) ||
            !export_ring(&ring->desc_gpa, q->virtq.desc, 16 * n) ||
            !export_ring(&ring->avail_gpa, q->virtq.avail, 6 + 2 * n) ||
            !export_ring(&ring->used_gpa, q->virtq.used, 6 + 8 * n)) return false;
        ring->ready = 1;
        ring->last_idx = q->last_idx;
        ring->num = n;
        if (ring->desc_gpa % 16 || ring->avail_gpa % 2 || ring->used_gpa % 4 ||
            !ring_cut(ring, dev->num_vqs == 2 && i == 0)) return false;
    }
    return true;
}
static uint64_t guest_counter_hz(void)
{
    uint64_t hz;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(hz));
    return hz;
}

#ifdef AGENTOS_GUEST_FP_TEST
#include "guest_fp.h"
#endif
#if defined(AGENTOS_GUEST_EL0_TEST) && !defined(AGENTOS_GUEST_IMPORT_TEST)
#define AOS_SOURCE_TIMER_HINT
/* The single VMM event loop owns both the generation and the arm bit. */
static uint64_t timer_retry_generation;
static bool timer_retry_armed;
static void timer_retry_publish(uint64_t value)
{
    __atomic_store_n((uint64_t *)EXPORT_TIMER_HINT_VA, value, __ATOMIC_RELEASE);
}
#endif

static bool export_refused(enum export_reason reason)
{
#ifdef AOS_SOURCE_TIMER_HINT
    if (reason == EXPORT_FP_CONTEXT || reason == EXPORT_TIMER) {
        timer_retry_generation += 2;
        timer_retry_publish(timer_retry_generation - 1);
    }
#endif
    __atomic_store_n((uint64_t *)EXPORT_REASON_VA, reason, __ATOMIC_RELEASE);
    return false;
}

static bool export_suspended_guest(uint64_t response)
{
    guest_export_t *out = (void *)EXPORT_VA;
    out->valid = 0;
#ifdef AOS_SOURCE_TIMER_HINT
    timer_retry_armed = false;
    timer_retry_publish(0);
#endif
    __atomic_store_n((uint64_t *)EXPORT_REASON_VA, EXPORT_OK, __ATOMIC_RELEASE);
    if (out->magic != EXPORT_MAGIC || out->version != EXPORT_VERSION)
        return export_refused(EXPORT_ABI);
    if (seL4_TCB_ReadRegisters(AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID,
            false, 0, SEL4_USER_CONTEXT_SIZE, &out->user) != seL4_NoError)
        return export_refused(EXPORT_USER_REGS);
    out->user_words = SEL4_USER_CONTEXT_SIZE;
    out->sys_words = seL4_VCPUReg_Num;
    for (unsigned i = 0; i < seL4_VCPUReg_Num; i++) {
        seL4_ARM_VCPU_ReadRegs_t reg =
            seL4_ARM_VCPU_ReadRegs(vmm_vcpu_cap(GUEST_BOOT_VCPU_ID), i);
        if (reg.error) return export_refused(EXPORT_SYS_REGS);
        out->sys[i] = reg.value;
    }
    if (!export_interrupts(out)) return export_refused(EXPORT_IRQ);
    bool busy;
    if (!export_device(&out->devices[0], export_block_probe(&busy)))
        return export_refused(busy ? EXPORT_BLOCK_BUSY : EXPORT_BLOCK_STATE);
    if (!export_device(&out->devices[1], export_net())) return export_refused(EXPORT_NET_STATE);
    if (!export_device(&out->devices[2], export_console())) return export_refused(EXPORT_CONSOLE_STATE);
    if (!export_net_link(out)) return export_refused(EXPORT_LINK);
#ifndef AGENTOS_GUEST_IMPORT_TEST
    if (!g_guest_time_state.paused) return export_refused(EXPORT_CLOCK);
    out->counter_hz = guest_counter_hz();
    if (!out->counter_hz) return export_refused(EXPORT_CLOCK);
    out->virtual_ticks = g_guest_time_state.host_counter_at_pause - out->sys[seL4_VCPUReg_CNTVOFF];
#endif
#ifdef AGENTOS_GUEST_FP_TEST
    if (!guest_fp_eligible(out)) {
        export_refused(EXPORT_FP_CONTEXT);
        __atomic_store_n(&out->valid, EXPORT_RETRY, __ATOMIC_RELEASE);
        return false;
    }
#if defined(AGENTOS_GUEST_EL0_TEST) && !defined(AGENTOS_GUEST_IMPORT_TEST)
    /* An asserted timer can have a VPPI pending before libvmm sees it.
     * Refuse before touching guest RAM or rebinding the source. The
     * receiver re-exports against a different physical counter origin. */
    const uint64_t ctl = out->sys[seL4_VCPUReg_CNTV_CTL];
    if ((ctl & 7u) == 5u) { /* ISTATUS, !IMASK, ENABLE */
        export_refused(EXPORT_TIMER);
        __atomic_store_n(&out->valid, EXPORT_RETRY, __ATOMIC_RELEASE);
        return false;
    }
#endif
    if (!guest_fp_transfer(out, false, response == IMPORT_REBASED)) {
        printf("[fp] save failed, quarantined\n");
        for (;;) seL4_Yield();
    }
    printf("[fp] saved\n");
#endif
    __atomic_store_n(&out->valid, response, __ATOMIC_RELEASE);
    return true;
}
#ifdef AGENTOS_GUEST_IMPORT_TEST
#include <platform/blk_layout.h>
static void guest_vmm_wait_blk_event(void);

static bool import_interrupts_valid(const guest_export_t *in)
{
    const struct gic_dist_map *fresh = vgic.registers;
    const struct gic_dist_map *image = (const void *)EXPORT_DIST_VA;
    const vgic_vcpu_t *v = &vgic.vgic_vcpu[0];
    if (!fresh || in->gic_version != 2 || fresh->typer != image->typer ||
        fresh->iidr != image->iidr || image->ctlr > 1 ||
        v->irq_queue.head != v->irq_queue.tail || in->queued >= MAX_IRQ_QUEUE_LEN)
        return false;
    /* A shadow records the IRQ ID but cannot distinguish active from
     * pending. Do not synthesize a new interrupt from an occupied LR. */
    for (unsigned i = 0; i < NUM_LIST_REGS; ++i)
        if (in->list[i] || v->lr_shadow[i].virq != VIRQ_INVALID) return false;
    for (unsigned i = 0; i < MAX_IRQ_QUEUE_LEN; ++i) {
        uint64_t code = in->pending[i];
        if (i >= in->queued) {
            if (code) return false;
            continue;
        }
        if (!code || code > NUM_VIRQS) return false;
        struct virq_handle *irq = virq_find_irq_data(&vgic, 0, (int)code - 1);
        if (!irq || irq->virq != (int)code - 1 || !irq->ack_fn) return false;
    }
    return true;
}

static bool import_volume(const guest_export_t *in, import_volume_sample_t *sample)
{
    static uint8_t block[AOS_BLK_TRANSFER_SIZE];
    uint64_t start, end;
    __asm__ volatile("isb; mrs %0, cntpct_el0" : "=r"(start) :: "memory");
    if (!aos_vmm_virtio_blk_read_boot((1u << 20) / AOS_BLK_TRANSFER_SIZE, 1,
            block, sizeof(block), guest_vmm_wait_blk_event)) return false;
    __asm__ volatile("isb; mrs %0, cntpct_el0" : "=r"(end) :: "memory");
    if (block[sizeof(in->expected_instance)] != '\n') return false;
    bool match = true;
    for (unsigned i = 0; i < sizeof(in->expected_instance); ++i) {
        uint8_t c = block[i];
        if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) return false;
        if (c != in->expected_instance[i]) match = false;
    }
    /* Publish only a well-formed lab ID, never the rest of the sector. */
    sample->read_ticks = end - start;
    memcpy(sample->observed, block, sizeof(sample->observed));
    return match;
}

/* Only a fresh, never-started VMM enters this path. QEMU's trusted
 * controller cannot submit CPtrs, host pointers or execution requests. */
#include <platform/guest_ring_cut.h>
_Static_assert(QUEUE_SIZE == AOS_CUT_MAX_QUEUE, "update the split queue limit");

static bool import_regions(const export_queue_t *q, aos_ring_cut_t *cut)
{
    uint64_t n = q->num;
    if (q->ready != 1 || q->last_idx > 65535 || !n || n > QUEUE_SIZE || (n & (n-1)))
        return false;
    uint64_t addr[] = {q->desc_gpa, q->avail_gpa, q->used_gpa};
    uint64_t len[] = {16*n, 6+2*n, 6+8*n};
    unsigned align[] = {16, 2, 4};
    for (unsigned i = 0; i < 3; ++i) {
        if (addr[i] % align[i] ||
            !aos_cut_span(cut, g_guest_profile->guest_gpa_base, g_guest_profile->ram_size,
                          addr[i], len[i])) return false;
    }
    return true;
}

static bool import_valid(const guest_export_t *in, virtio_device_t **devices)
{
    /* Single-threaded receiver. Keep the bounded scratch table off-stack. */
    static aos_ring_cut_t cut;
#ifdef AGENTOS_GUEST_FP_TEST
    if (!guest_fp_eligible(in)) return false;
#endif
    cut.count = 0;
    if (in->magic != EXPORT_MAGIC || in->version != EXPORT_VERSION || in->frames != EXPORT_FRAMES ||
        in->counter_hz != guest_counter_hz() ||
        in->gpa != g_guest_profile->guest_gpa_base || in->user_words != SEL4_USER_CONTEXT_SIZE ||
        in->sys_words != seL4_VCPUReg_Num) return false;
    for (unsigned i = 0; i < 3; ++i) {
        const export_device_t *s = &in->devices[i];
        const virtio_device_t *dev = devices[i];
        if (!dev || !dev->vqs || s->id != dev->regs.DeviceID || s->irq != dev->virq ||
            s->count != dev->num_vqs || s->count != (i ? 2u : 1u) ||
            s->queue_sel >= s->count || s->features_ok > 1 ||
            !(s->status & 4) || (s->status & ~15ULL) || s->interrupt_status > 3 ||
            s->generation > UINT32_MAX || s->device_sel > 1 || s->driver_sel > 1 ||
            s->notify >= s->count) return false;
        for (unsigned j = 0; j < s->count; ++j)
            if (!import_regions(&s->queues[j], &cut) ||
                !ring_cut(&s->queues[j], i != 0 && j == 0)) return false;
    }
    if (cut.count != AOS_CUT_METADATA) return false;
    uint64_t base = g_guest_profile->guest_gpa_base;
    for (unsigned i = 1; i <= 2; ++i) {
        const export_queue_t *q = &in->devices[i].queues[0];
        if (!aos_cut_rx(&cut, base, g_guest_profile->ram_size,
                        (const void *)(guest_ram_vaddr + (q->desc_gpa - base)),
                        (const void *)(guest_ram_vaddr + (q->avail_gpa - base)),
                        q->num, q->last_idx)) return false;
    }
    return import_interrupts_valid(in) && import_net_compatible(in);
}

static void import_device(virtio_device_t *dev, const export_device_t *s)
{
    /* Preserve all fresh callback, backend and IRQ bindings. */
    dev->regs.Status = s->status;
    dev->regs.InterruptStatus = s->interrupt_status;
    dev->regs.ConfigGeneration = s->generation;
    dev->regs.QueueSel = s->queue_sel;
    dev->regs.DeviceFeaturesSel = s->device_sel;
    dev->regs.DriverFeaturesSel = s->driver_sel;
    dev->regs.QueueNotify = s->notify;
    dev->features_happy = s->features_ok;
    for (unsigned j = 0; j < s->count; ++j) {
        const export_queue_t *r = &s->queues[j];
        virtio_queue_handler_t *q = &dev->vqs[j];
        q->virtq.num = r->num;
        q->last_idx = r->last_idx;
        q->virtq.desc = (void *)(guest_ram_vaddr + (r->desc_gpa - g_guest_profile->guest_gpa_base));
        q->virtq.avail = (void *)(guest_ram_vaddr + (r->avail_gpa - g_guest_profile->guest_gpa_base));
        q->virtq.used = (void *)(guest_ram_vaddr + (r->used_gpa - g_guest_profile->guest_gpa_base));
        q->ready = true;
    }
}

#ifdef AGENTOS_GUEST_EXECUTE_TEST
#include "contracts/guest_gic_caps.h"
/* GICV is mapped only in the guest. A fresh seL4 VCPU has no enabled
 * GIC CPU interface. Initialise the fixed Linux GICv2 profile from a
 * short EL1 stub before accepting any snapshot bytes. No guest kernel
 * runs here. The subsequent import replaces the entire scratch page. */
__asm__(".pushsection .rodata\n.balign 4\n"
        "gic_setup_start:\n"
        "mov w2, #0xf0\nstr w2, [x0,#4]\n"
        "mov w2, #1\nstr w2, [x0]\ndsb sy\nisb\n"
        "ldr w2, [x0,#4]\nstr w2, [x1,#4]\n"
        "ldr w2, [x0]\nstlr w2, [x1]\n"
        "1: b 1b\ngic_setup_end:\n.popsection\n");
extern const unsigned char gic_setup_start[], gic_setup_end[];
static bool prepare_cpu_interface(void)
{
    uintptr_t base = g_guest_profile->guest_gpa_base;
    uint32_t *result = (void *)(guest_ram_vaddr + 256);
    size_t size = (uintptr_t)gic_setup_end - (uintptr_t)gic_setup_start;
    if (!size || size > 256) return false;
    __builtin_memcpy((void *)guest_ram_vaddr, gic_setup_start, size);
    result[0] = result[1] = 0;
    __asm__ volatile("dsb sy; isb" ::: "memory");
    vcpu_reset(GUEST_BOOT_VCPU_ID);
    seL4_CPtr tcb = AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID;
    seL4_UserContext r = {.pc=base, .spsr=0x3c5, .x0=AOS_GUEST_GIC_IPA, .x1=base+256};
    if (seL4_TCB_WriteRegisters(tcb, true, 0, 7, &r) != seL4_NoError) return false;
    uint64_t start, now;
    __asm__ volatile("mrs %0, cntpct_el0" : "=r"(start));
    while (!__atomic_load_n(result, __ATOMIC_ACQUIRE)) {
        seL4_Yield();
        __asm__ volatile("mrs %0, cntpct_el0" : "=r"(now));
        if (now - start > 3 * guest_counter_hz()) break;
    }
    if (seL4_TCB_Suspend(tcb) != seL4_NoError) return false;
    printf("[import] GICV ctl=%x pmr=%x\n", result[0], result[1]);
    return (result[0] & 1) && result[1] == 0xf0;
}
#endif

static bool import_stopped(void)
{
    guest_export_t *in = (void *)EXPORT_VA;
    virtio_device_t *devices[] = {export_block_idle(), export_net(), export_console()};
    if (guest_started || g_guest_startable) return false;
#ifdef AGENTOS_GUEST_EXECUTE_TEST
    if (!prepare_cpu_interface()) return false;
#endif
    if (seL4_SchedContext_UnbindObject(AOS_GUEST_SC_CAP_BASE + GUEST_BOOT_VCPU_ID,
            AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID) != seL4_NoError) return false;
#ifdef AGENTOS_GUEST_FP_TEST
    /* Root and VMM must agree before the controller sees READY. */
    if (in->version != EXPORT_VERSION) return false;
#endif
#ifdef AGENTOS_RECEIVER_STANDBY_READ
    /* Exercise the existing block queues on the private blank standby.
     * Never reuse this result for the instance check on the staged disk. */
    static uint8_t blank[AOS_BLK_TRANSFER_SIZE];
    if (!aos_vmm_virtio_blk_read_boot(0, 1, blank, sizeof(blank),
            guest_vmm_wait_blk_event)) return false;
    for (size_t i = 0; i < sizeof(blank); ++i)
        if (blank[i] != 0) return false;
    printf("[import] standby block zero verified\n");
#endif
#ifdef AGENTOS_RECEIVER_RING
    if (!receiver_ring_ready()) return false;
    printf("[import] receiver private log ring ready\n");
#endif
    __atomic_store_n(&in->valid, IMPORT_READY, __ATOMIC_RELEASE);
    for (;;) {
        while (__atomic_load_n(&in->valid, __ATOMIC_ACQUIRE) != IMPORT_SUBMIT)
            seL4_Yield();
        import_volume_sample_t *sample = (void *)IMPORT_VOLUME_VA;
        memset(sample, 0, sizeof(*sample));
        if (import_valid(in, devices) && import_volume(in, sample)) break;
        __atomic_store_n(&in->valid, IMPORT_REJECT, __ATOMIC_RELEASE);
        /* Yield forfeits the current refill. Give a new submission one
         * millisecond before yielding again in the fault-injection lab.
         * The VMM remains subject to the same MCS budget. */
        uint64_t start, now;
        __asm__ volatile("mrs %0, cntpct_el0" : "=r"(start));
        while (__atomic_load_n(&in->valid, __ATOMIC_ACQUIRE) == IMPORT_REJECT) {
            __asm__ volatile("mrs %0, cntpct_el0" : "=r"(now));
            if (now - start >= guest_counter_hz() / 1000u) break;
        }
    }
    __atomic_store_n(&in->valid, IMPORT_APPLY, __ATOMIC_RELEASE);
#ifdef AGENTOS_GUEST_FP_TEST
    if (!guest_fp_transfer(in, true, true)) return false;
    printf("[fp] loaded\n");
#endif
    if (seL4_TCB_WriteRegisters(AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID,
            false, 0, SEL4_USER_CONTEXT_SIZE, &in->user) != seL4_NoError) return false;
    for (unsigned i = 0; i < seL4_VCPUReg_Num; ++i)
        if (seL4_ARM_VCPU_WriteRegs(vmm_vcpu_cap(GUEST_BOOT_VCPU_ID), i, in->sys[i])
                != seL4_NoError) return false;
    for (unsigned i = 0; i < 3; ++i) import_device(devices[i], &in->devices[i]);
    import_console_cursor(in->devices[2].queues[0].last_idx);
    import_net_status(in->net_status);
    __builtin_memcpy(vgic.registers, (const void *)EXPORT_DIST_VA, sizeof(struct gic_dist_map));
    for (unsigned i = 0; i < in->queued; ++i) {
        struct virq_handle *irq = virq_find_irq_data(&vgic, 0, (int)in->pending[i] - 1);
        if (!irq || !vgic_irq_enqueue(&vgic, 0, irq)) return false;
    }
    /* Erase the input before independent kernel and device readback. */
    memset(&in->user, 0, sizeof(in->user));
    memset(in->sys, 0, sizeof(in->sys));
    memset(in->devices, 0, sizeof(in->devices));
    memset((void *)EXPORT_DIST_VA, 0, sizeof(struct gic_dist_map));
    memset(&in->gic_version, 0, sizeof(*in) - __builtin_offsetof(guest_export_t, gic_version));
    /* Once a response is published, the controller can already have
     * replaced it with the next request. Keep success local. */
    if (!export_suspended_guest(1)) return false;
    while (__atomic_load_n(&in->valid, __ATOMIC_ACQUIRE) != IMPORT_REBASE)
        seL4_Yield();
    /* The receiver has a different physical counter origin. A negative
     * offset is represented modulo 2^64, exactly as for CNTVCT_EL0. */
    vcpu_pause_time(GUEST_BOOT_VCPU_ID, &g_guest_time_state);
    if (!g_guest_time_state.paused) return false;
    in->receiver_counter = g_guest_time_state.host_counter_at_pause;
    seL4_CPtr cap = vmm_vcpu_cap(GUEST_BOOT_VCPU_ID);
    if (seL4_ARM_VCPU_WriteRegs(cap, seL4_VCPUReg_CNTVOFF,
            in->receiver_counter - in->virtual_ticks) != seL4_NoError) return false;
    seL4_ARM_VCPU_ReadRegs_t offset = seL4_ARM_VCPU_ReadRegs(cap, seL4_VCPUReg_CNTVOFF);
    seL4_ARM_VCPU_ReadRegs_t cval = seL4_ARM_VCPU_ReadRegs(cap, seL4_VCPUReg_CNTV_CVAL);
    if (offset.error || cval.error || in->receiver_counter - offset.value != in->virtual_ticks ||
        cval.value != in->sys[seL4_VCPUReg_CNTV_CVAL]) return false;
    in->receiver_offset = offset.value;
    in->receiver_cval = cval.value;
    __atomic_store_n(&in->valid, IMPORT_REBASED, __ATOMIC_RELEASE);
    return true;
}
#endif
#endif
static bool guest_vmm_suspend_guest_tcb(void)
{
#ifdef CONFIG_KERNEL_MCS
    /* TCB_Suspend (including ReadRegisters with suspend=true) cancels IPC.
     * A queued VGIC maintenance fault must survive the pause, otherwise
     * libvmm can retain an in-flight IRQ whose completion was discarded.
     * Remove only execution budget; the VMM can still handle and reply to
     * faults while the guest has no SC and cannot execute. */
    seL4_Error err = seL4_SchedContext_UnbindObject(
        (seL4_SchedContext)(AOS_GUEST_SC_CAP_BASE + GUEST_BOOT_VCPU_ID),
        (seL4_CPtr)(AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID));
#else
    seL4_UserContext regs = {0};
    seL4_Error err = seL4_TCB_ReadRegisters(
        (seL4_CPtr)(AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID),
        true,
        0,
        SEL4_USER_CONTEXT_SIZE,
        &regs);
#endif
    if (err != seL4_NoError) {
        LOG_VMM_ERR("Profile guest suspend failed: %d\n", (int)err);
        return false;
    }
    LOG_VMM("Profile guest suspend: pausing virtual time\n");
    vcpu_pause_time(GUEST_BOOT_VCPU_ID, &g_guest_time_state);
    guest_vmm_lifecycle_timer_snapshot("suspended");
#ifdef AGENTOS_GUEST_EXPORT_TEST
    export_suspended_guest(1);
#endif
    LOG_VMM("Profile guest suspend: complete\n");
    return true;
}

static bool guest_vmm_resume_guest_tcb(void)
{
    vcpu_resume_time(GUEST_BOOT_VCPU_ID, &g_guest_time_state);
    guest_vmm_lifecycle_timer_snapshot("resuming");
#ifdef CONFIG_KERNEL_MCS
    seL4_Error err = seL4_SchedContext_Bind(
        (seL4_SchedContext)(AOS_GUEST_SC_CAP_BASE + GUEST_BOOT_VCPU_ID),
        (seL4_CPtr)(AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID));
#else
    seL4_Error err = seL4_TCB_Resume(
        (seL4_CPtr)(AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID));
#endif
    if (err != seL4_NoError) {
        LOG_VMM_ERR("Profile guest resume failed: %d\n", (int)err);
        vcpu_pause_time(GUEST_BOOT_VCPU_ID, &g_guest_time_state);
        return false;
    }
#ifdef AGENTOS_GUEST_EXPORT_TEST
    guest_export_t *out = (void *)EXPORT_VA;
#ifdef AOS_SOURCE_TIMER_HINT
    timer_retry_armed = out->valid == EXPORT_RETRY;
#endif
    out->valid = 0;
    memset(&out->user, 0, sizeof(out->user));
    memset(out->sys, 0, sizeof(out->sys));
    memset(out->devices, 0, sizeof(out->devices));
    out->counter_hz = out->virtual_ticks = 0;
    memset((void *)EXPORT_DIST_VA, 0, sizeof(struct gic_dist_map));
    memset(&out->gic_version, 0, sizeof(*out) - __builtin_offsetof(guest_export_t, gic_version));
#endif
    LOG_VMM("Profile guest resume: TCB runnable\n");
    /* Deliver frames retained by net_pd and block responses queued by
     * blk_virt only after the guest is runnable. */
    aos_vmm_virtio_net_rx_ready();
    aos_vmm_virtio_blk_resp_ready();
    return true;
}

static void guest_vmm_quiesce_timer(void)
{
    vmm_vcpu_arm_ack_vppi(GUEST_BOOT_VCPU_ID, GUEST_VTIMER_IRQ);
}

bool aos_vmm_serial_detach(void)
{
    if (!serial_attached) return true;
    const uint32_t slot =
#if defined(AGENTOS_GUEST_SECONDARY)
        1u;
#else
        0u;
#endif
    if (!serial_virt_client_detach(slot)) return false;
    serial_attached = false;
    serial_endpoint = (aos_serial_endpoint_t){0};
    return true;
}

#ifdef AGENTOS_GUEST_QUEUE_RECYCLE_TEST
#include "contracts/guest_queue_caps.h"
#include "contracts/guest_ram_caps.h"
#include "contracts/guest_graphics_caps.h"
#include "contracts/guest_paging_caps.h"
#include "contracts/guest_gic_caps.h"
#include <platform/guest_paging.h>
#include <platform/guest_execution.h>
static bool guest_paging_recycle_test(void)
{
    uintptr_t va = AOS_NET_SHMEM_VA;
#ifdef AGENTOS_GUEST_SECONDARY
    va += AOS_NET_CLIENT_STRIDE;
#endif
    volatile uint64_t *memory = (volatile uint64_t *)va;
    const size_t bytes = (size_t)1u << AOS_GUEST_QUEUE_POOL_BITS;
    for (unsigned pass = 0; pass < 2; ++pass) {
        if (!aos_vmm_guest_paging_release() || !aos_vmm_guest_paging_rebuild()) return false;
        if (seL4_Untyped_Retype(AOS_GUEST_QUEUE_POOL_BASE,
                seL4_ARM_LargePageObject, 0u, AOS_GUEST_RAM_SELF_CNODE,
                0u, 0u, AOS_GUEST_QUEUE_TEST_FRAME, 1u) != seL4_NoError) return false;
        if (!aos_vmm_guest_page_map(AOS_GUEST_QUEUE_TEST_FRAME, 0x40000000u)) return false;
        if (seL4_CNode_Copy(AOS_GUEST_RAM_SELF_CNODE,
                AOS_GUEST_QUEUE_TEST_COPY, AOS_GUEST_RAM_CNODE_BITS,
                AOS_GUEST_RAM_SELF_CNODE, AOS_GUEST_QUEUE_TEST_FRAME,
                AOS_GUEST_RAM_CNODE_BITS, seL4_AllRights) != seL4_NoError) return false;
        if (seL4_ARM_Page_Map(AOS_GUEST_QUEUE_TEST_COPY, AOS_GUEST_RAM_VMM_VSPACE,
                va, seL4_AllRights, seL4_ARM_Default_VMAttributes) != seL4_NoError) return false;
        for (size_t i = 0; i < bytes / sizeof(*memory); ++i) {
            if (memory[i]) return false;
            memory[i] = UINT64_C(0x504147494e470001) ^ i ^ pass;
        }
        /* An ordinary small test frame at the GIC IPA exercises the deeper
         * table hierarchy, without granting a hardware device capability. */
        if (seL4_Untyped_Retype(AOS_GUEST_EXECUTION_POOL_CAP,
                seL4_ARM_SmallPageObject, 0u, AOS_GUEST_RAM_SELF_CNODE,
                0u, 0u, AOS_GUEST_IPC_FRAME_CAP, 1u) != seL4_NoError ||
            !aos_vmm_guest_page_map(AOS_GUEST_IPC_FRAME_CAP, AOS_GUEST_GIC_IPA)) return false;
        if (!aos_vmm_guest_execution_release() || !aos_vmm_guest_execution_rebuild()) return false;
        seL4_UserContext context = {0};
        const unsigned registers = sizeof(context) / sizeof(seL4_Word);
        if (seL4_TCB_ReadRegisters(AOS_GUEST_TCB_CAP_BASE, false, 0,
                registers, &context) != seL4_NoError || context.pc || context.sp) return false;
        context.pc = 0x40000000u + pass * 4u;
        context.sp = 0x40100000u;
        if (seL4_TCB_WriteRegisters(AOS_GUEST_TCB_CAP_BASE, false, 0,
                registers, &context) != seL4_NoError) return false;
        context = (seL4_UserContext){0};
        if (seL4_TCB_ReadRegisters(AOS_GUEST_TCB_CAP_BASE, false, 0,
                registers, &context) != seL4_NoError ||
                context.pc != 0x40000000u + pass * 4u || context.sp != 0x40100000u) return false;
        if (seL4_CNode_Revoke(AOS_GUEST_RAM_SELF_CNODE, AOS_GUEST_QUEUE_POOL_BASE,
                AOS_GUEST_RAM_CNODE_BITS) != seL4_NoError ||
            seL4_CNode_Revoke(AOS_GUEST_RAM_SELF_CNODE, AOS_GUEST_EXECUTION_POOL_CAP,
                AOS_GUEST_RAM_CNODE_BITS) != seL4_NoError ||
            !aos_vmm_guest_paging_release()) return false;
        const seL4_CPtr retired[] = {AOS_GUEST_RAM_GUEST_VSPACE, AOS_GUEST_PAGING_TABLE_BASE,
            AOS_GUEST_TCB_CAP_BASE, AOS_GUEST_VCPU_CAP_BASE, AOS_GUEST_SC_CAP_BASE,
            AOS_GUEST_IPC_FRAME_CAP};
        for (unsigned i = 0; i < sizeof(retired) / sizeof(*retired); ++i)
            if (seL4_CNode_Copy(AOS_GUEST_RAM_SELF_CNODE,
                    AOS_GUEST_QUEUE_TEST_COPY, AOS_GUEST_RAM_CNODE_BITS,
                    AOS_GUEST_RAM_SELF_CNODE, retired[i], AOS_GUEST_RAM_CNODE_BITS,
                    seL4_AllRights) != seL4_FailedLookup) return false;
    }
    microkit_dbg_puts("guest execution recycle: fresh stopped objects and registers verified\n");
    return true;
}
static bool guest_queue_recycle_test(void)
{
    const size_t bytes = (size_t)1u << AOS_GUEST_QUEUE_POOL_BITS;
    uintptr_t va = AOS_NET_SHMEM_VA;
#ifdef AGENTOS_GUEST_SECONDARY
    va += AOS_NET_CLIENT_STRIDE;
#endif
    volatile uint64_t *memory = (volatile uint64_t *)va;
    unsigned count = AOS_GUEST_QUEUE_INPUT;
#ifdef AGENTOS_GUEST_INPUT
    count = AOS_GUEST_QUEUE_POOL_COUNT;
#endif
    unsigned total = count;
#ifdef AGENTOS_GUEST_GRAPHICS
    total += AOS_GUEST_GRAPHICS_POOL_COUNT;
    _Static_assert(AOS_GUEST_GRAPHICS_POOL_BITS == AOS_GUEST_QUEUE_POOL_BITS,
                   "recycle probe frame sizes agree");
#endif
    /* The old network mapping is gone, but the VMM's own page tables remain.
     * Reuse that address only after all service detach acknowledgments. */
    for (unsigned kind = 0; kind < total; kind++) {
        seL4_CPtr pool = kind < count ? AOS_GUEST_QUEUE_POOL_BASE + kind
            : AOS_GUEST_GRAPHICS_POOL_BASE + kind - count;
        for (unsigned pass = 0; pass < 2; pass++) {
            if (seL4_Untyped_Retype(pool,
                    seL4_ARM_LargePageObject, 0u, AOS_GUEST_RAM_SELF_CNODE,
                    0u, 0u, AOS_GUEST_QUEUE_TEST_FRAME, 1u) != seL4_NoError)
                return false;
            if (seL4_ARM_Page_Map(AOS_GUEST_QUEUE_TEST_FRAME,
                    AOS_GUEST_RAM_VMM_VSPACE, va, seL4_AllRights,
                    seL4_ARM_Default_VMAttributes) != seL4_NoError) return false;
            for (size_t i = 0; i < bytes / sizeof(*memory); i++) {
                if (memory[i] != 0u) return false;
                memory[i] = UINT64_C(0xcafe001100000001) ^ (i << 1u) ^ kind;
            }
            if (seL4_CNode_Revoke(AOS_GUEST_RAM_SELF_CNODE,
                    pool,
                    AOS_GUEST_RAM_CNODE_BITS) != seL4_NoError) return false;
            if (seL4_CNode_Copy(AOS_GUEST_RAM_SELF_CNODE,
                    AOS_GUEST_QUEUE_TEST_COPY, AOS_GUEST_RAM_CNODE_BITS,
                    AOS_GUEST_RAM_SELF_CNODE, AOS_GUEST_QUEUE_TEST_FRAME,
                    AOS_GUEST_RAM_CNODE_BITS, seL4_AllRights) != seL4_FailedLookup)
                return false;
        }
    }
    return true;
}
#endif

#ifdef AGENTOS_GUEST_RAM_RECYCLE_TEST
static bool guest_restore_embedded_images_test(void)
{
    if (g_guest_profile->flags & AOS_GUEST_PROFILE_INITRD_FROM_MEDIA) return false;
    const aos_guest_boot_images_t images = {
        .kernel = _guest_kernel_image,
        .kernel_size = _guest_kernel_image_end - _guest_kernel_image,
        .dtb = _guest_dtb_image,
        .dtb_size = _guest_dtb_image_end - _guest_dtb_image,
        .initrd = _guest_initrd_image,
        .initrd_size = _guest_initrd_image_end - _guest_initrd_image,
    };
    aos_guest_boot_plan_t restored = {0};
    if (aos_guest_boot_prepare(&restored, g_guest_profile, guest_ram_vaddr, &images,
            g_guest_profile->kernel_format == AOS_GUEST_KERNEL_LINUX_IMAGE
                ? linux_setup_images : NULL) != AOS_GUEST_BOOT_OK) return false;
    const uintptr_t destinations[] = {restored.kernel_hva, restored.dtb_hva, restored.initrd_hva};
    const void *sources[] = {images.kernel, images.dtb, images.initrd};
    const size_t sizes[] = {images.kernel_size, images.dtb_size, images.initrd_size};
    for (unsigned artifact = 0; artifact < 3; ++artifact) {
        const volatile uint8_t *destination = (const volatile uint8_t *)destinations[artifact];
        const uint8_t *source = sources[artifact];
        for (size_t byte = 0; byte < sizes[artifact]; ++byte)
            if (destination[byte] != source[byte]) return false;
    }
    g_guest_boot_plan = restored;
    return true;
}
#endif

static bool guest_vmm_teardown(void)
{
#ifdef AGENTOS_GUEST_FP_REUSE_TEST
    if (!fp_check_generation(true)) {
        printf("[fp-reuse] dirty check failed\n");
        return false;
    }
#endif
    bool done = aos_guest_teardown_step(&guest_teardown, g_guest_profile->ram_size);
    if (guest_teardown.execution_released) {
        guest_started = false;
        g_guest_startable = false;
    }
#ifdef AGENTOS_GUEST_QUEUE_RECYCLE_TEST
    static bool probe_attempted, probe_passed;
    if (done && !probe_attempted) {
        probe_attempted = true;
        probe_passed = guest_queue_recycle_test();
        microkit_dbg_puts(probe_passed
            ? "guest queue recycle: zero pages and stale caps verified\n"
            : "guest queue recycle: FAILED\n");
#ifdef AGENTOS_GUEST_GRAPHICS
        if (probe_passed)
            microkit_dbg_puts("guest graphics recycle: queue and arena pools verified\n");
#endif
    }
    static bool paging_attempted, paging_passed;
    if (done && probe_passed && !paging_attempted) {
        paging_attempted = true;
        paging_passed = guest_paging_recycle_test();
        microkit_dbg_puts(paging_passed
            ? "guest paging recycle: fresh VSpaces and page tables verified\n"
            : "guest paging recycle: FAILED\n");
    }
    if (done && (!probe_passed || !paging_passed)) return false;
#endif
    if (done) fault_reset_vm_exception_handlers();
    if (done) microkit_dbg_puts("guest teardown: execution and RAM revoked\n");
    if (done) microkit_dbg_puts("guest teardown: private paging revoked\n");
    if (done) microkit_dbg_puts("guest teardown: network queues detached\n");
    if (done) microkit_dbg_puts("guest teardown: block queues detached\n");
    if (done) microkit_dbg_puts("guest teardown: serial queues detached\n");
    if (done) microkit_dbg_puts("guest teardown: private queue pages revoked\n");
#ifdef AGENTOS_GUEST_GRAPHICS
    if (done) microkit_dbg_puts("guest teardown: framebuffer queues detached\n");
    if (done) microkit_dbg_puts("guest teardown: private graphics pages revoked\n");
#endif
#ifdef AGENTOS_GUEST_INPUT
    if (done) microkit_dbg_puts("guest teardown: input queues detached\n");
#endif
    return done;
}

static bool guest_vmm_push_input(uint32_t event_type, const uint8_t *bytes,
                                 uint32_t length)
{
    (void)event_type;
    /*
     * A probed virtio-console is not necessarily the guest's system console:
     * FreeBSD attaches the transport while retaining PL011.  Select virtio
     * only after the guest has emitted traffic through it.  Once selected, a
     * full ingress queue remains retryable backpressure and must not fall
     * through to PL011.
     */
    if (aos_vmm_virtio_console_tx_active()) {
        return aos_vmm_virtio_console_push_rx_bytes(bytes, length);
    }
    if (length > GUEST_CONSOLE_RX_RING_SIZE - console_rx_count) return false;
    for (uint32_t i = 0u; i < length; i++) {
        if (!console_rx_push(bytes[i])) return false;
    }
    if (length != 0u) {
        LOG_VMM("PL011 console input: queued %u byte(s), imsc=0x%x pending=0x%x\n",
                (unsigned)length, (unsigned)pl011_imsc,
                (unsigned)pl011_pending_irqs());
        pl011_maybe_inject_irq();
    }
    return true;
}

static uint32_t guest_vmm_drain_console(uint8_t *bytes, uint32_t capacity)
{
    /*
     * PL011 contains earlycon bytes. Once hvc0 is active, all usable
     * console/login traffic comes from the sDDF-backed virtio-console.
     */
    uint32_t length = console_tx_drain(bytes, capacity);
    return length + aos_vmm_virtio_console_drain_tx(
        bytes + length, capacity - length);
}

static uint32_t guest_serial_output(uint8_t *bytes, uint32_t capacity, void *ctx)
{
    (void)ctx;
    return guest_vmm_drain_console(bytes, capacity);
}

static bool guest_serial_input(const uint8_t *bytes, uint32_t length, void *ctx)
{
    (void)ctx;
    bool accepted = guest_vmm_push_input(CC_INPUT_TEXT, bytes, length);
    static bool reported;
    if (accepted && length && !reported) {
        LOG_VMM("serial_virt: input accepted by guest console adapter\n");
        reported = true;
    }
    return accepted;
}

static void guest_serial_service(void)
{
    if (!serial_attached) return;
    const aos_serial_endpoint_ops_t ops = {
        .output = guest_serial_output, .input = guest_serial_input,
    };
    uint32_t old_state = __atomic_load_n(&serial_endpoint.channel.meta->guest_state,
                                        __ATOMIC_RELAXED);
    __atomic_store_n(&serial_endpoint.channel.meta->guest_state, g_guest_state,
                     __ATOMIC_RELEASE);
    bool changed = aos_serial_endpoint_step(&serial_endpoint, &ops,
        guest_started && g_guest_state == GUEST_STATE_RUNNING);
    pl011_maybe_inject_irq();
    if (changed || old_state != g_guest_state)
        seL4_Signal(PD_CNODE_SLOT_SERIAL_VIRT_NOTIFY);
}

static seL4_MessageInfo_t guest_vmm_rpc(seL4_MessageInfo_t info)
{
    (void)info;
    sel4_msg_t req = {0};
    sel4_msg_t rep = {0};
    _sel4_mrs_to_msg(&req);

    /* Media staging can receive lifecycle IPC while init still holds RAM
     * pointers. Do not allow teardown or boot to re-enter initialization. */
    if (guest_initializing || g_guest_profile == NULL) {
        rep.opcode = GUEST_ERR_NOT_READY;
        _sel4_msg_to_mrs(&rep);
        return seL4_MessageInfo_new((seL4_Word)rep.opcode, 0, 0,
                                    (seL4_Word)_SEL4_MR_COUNT);
    }

    const aos_guest_vmm_runtime_t runtime = {
        .os_type = g_guest_profile->control_type,
        .guest_id = 0u,
        .state = &g_guest_state,
        .started = &guest_started,
        .start = guest_vmm_start_guest,
        .suspend = guest_vmm_suspend_guest_tcb,
        .resume = guest_vmm_resume_guest_tcb,
        .quiesce_timer = guest_vmm_quiesce_timer,
        .teardown = guest_vmm_teardown,
        .reset = guest_vmm_reset,
        .push_input = guest_vmm_push_input,
        .drain_console = guest_vmm_drain_console,
    };
    if (aos_guest_vmm_lifecycle_rpc(&req, &rep, &runtime)) {
        guest_serial_service();
        _sel4_msg_to_mrs(&rep);
        return seL4_MessageInfo_new((seL4_Word)rep.opcode, 0, 0,
                                    (seL4_Word)_SEL4_MR_COUNT);
    }

    rep.opcode = GUEST_ERR_PROTOCOL_VIOLATION;

    _sel4_msg_to_mrs(&rep);
    return seL4_MessageInfo_new((seL4_Word)rep.opcode, 0, 0,
                                (seL4_Word)_SEL4_MR_COUNT);
}

/* The VMM listen endpoint, recorded before init() so pre-boot media staging
 * can block on it (see guest_vmm_wait_blk_event). */
static seL4_CPtr g_vmm_listen_ep;

/*
 * One blocking receive on the VMM endpoint while the guest is not running.
 * Used by the profile-initrd staging path, which issues its own sDDF block
 * requests and must wait for blk_virt (a lower-priority PD) to answer.  A
 * guest-control RPC that lands meanwhile is answered normally; other
 * labels (RESP_READY, stray notifications) just return to the caller, which
 * re-checks its response queue.
 */
static void guest_vmm_wait_blk_event(void)
{
    /* Reconstruction runs after the initiating NOT_READY reply. No outer
     * reply object is held here; nested lifecycle requests are rejected by
     * guest_initializing while the block service completes media staging. */
    seL4_Word badge = 0u;
#ifdef CONFIG_KERNEL_MCS
    seL4_MessageInfo_t info =
        seL4_Recv(g_vmm_listen_ep, &badge, AGENTOS_IPC_REPLY_CAP);
#else
    seL4_MessageInfo_t info = seL4_Recv(g_vmm_listen_ep, &badge);
#endif
    /* Bound notifications do not carry a fresh IPC tag. In particular a
     * block completion may arrive before this receive begins. */
    if (badge & (BLK_VIRT_VMM_WAKE_BADGE | SERIAL_VIRT_VMM_WAKE_BADGE | NET_VIRT_VMM_WAKE_BADGE)) return;
#ifdef AGENTOS_GUEST_INPUT
    if (badge & AOS_INPUT_VMM_WAKE_BADGE) return;
#endif
    seL4_Word label = seL4_MessageInfo_get_label(info);

    if (aos_guest_vmm_loop_is_rpc(label)) {
        seL4_MessageInfo_t reply = guest_vmm_rpc(info);
#ifdef CONFIG_KERNEL_MCS
        seL4_Send(AGENTOS_IPC_REPLY_CAP, reply);
#else
        seL4_Reply(reply);
#endif
    }
}

/* ─── VCPU Affinity ──────────────────────────────────────────────────── */

/*
 * vmm_set_affinity — pin a guest VCPU to a set of host CPUs.
 *
 * Stores the requested affinity mask for slot_id.  The mask is applied
 * via seL4_TCB_SetAffinity the next time the scheduler selects this slot.
 * On single-core builds this is a no-op (all VCPUs share the one core).
 *
 * @param slot_id  VM slot index (0..VMM_MAX_SLOTS-1)
 * @param cpu_mask bitmask of allowed host CPUs (bit N = core N allowed)
 * @returns 0 on success, -1 if slot_id is out of range
 */
int vmm_set_affinity(uint8_t slot_id, uint32_t cpu_mask)
{
    if (slot_id >= VMM_MAX_SLOTS) return -1;
    vmm_affinity[slot_id] = cpu_mask;
    /*
     * On a multi-core seL4 build, apply affinity to the VCPU thread:
     *
     *   seL4_CPtr vcpu_tcb = microkit_vcpu_tcb(slot_id);
     *   seL4_TCB_SetAffinity(vcpu_tcb, __builtin_ctz(cpu_mask));
     *
     * Until Microkit exposes vcpu TCB caps we record the mask and log.
     */
    LOG_VMM("vmm_set_affinity: slot=%u cpu_mask=0x%x stored\n",
            (unsigned)slot_id, (unsigned)cpu_mask);
    return 0;
}

/* ─── IRQ Injection ──────────────────────────────────────────────────── */

/*
 * vmm_inject_irq — inject a virtual IRQ into a guest VM slot.
 *
 * In the single-VCPU VMM (this PD manages one guest), slot_id must
 * be 0; other slot IDs are invalid.  The IRQ is injected via libvmm's
 * virq_inject() which posts it into the virtual GIC distributor.
 *
 * This stub can be extended to support per-slot VCPU contexts once the
 * multiplexer is wired to manage multiple guests in a single VMM PD.
 *
 * @param slot_id  VM slot index (must be 0 for this single-guest VMM)
 * @param irq_num  virtual IRQ number (e.g., 32 + virtio queue IRQ offset)
 * @returns 0 on success, -1 if slot_id is invalid or inject fails
 */
int vmm_inject_irq(uint8_t slot_id, uint32_t irq_num)
{
    if (slot_id >= VMM_MAX_SLOTS) return -1;

    if (!guest_started) {
        LOG_VMM_ERR("vmm_inject_irq: guest not started (slot=%u irq=%u)\n",
                    (unsigned)slot_id, (unsigned)irq_num);
        return -1;
    }

    /*
     * virq_inject() delivers an IRQ to the guest VCPU via the virtual GIC.
     * GUEST_BOOT_VCPU_ID is the only VCPU in this single-guest configuration.
     * A multi-guest extension would index by slot_id.
     */
    bool ok = virq_inject((int)irq_num);
    if (!ok) {
        LOG_VMM_ERR("vmm_inject_irq: virq_inject failed (slot=%u irq=%u)\n",
                    (unsigned)slot_id, (unsigned)irq_num);
        return -1;
    }

    LOG_VMM("vmm_inject_irq: injected irq=%u into slot=%u\n",
            (unsigned)irq_num, (unsigned)slot_id);
    return 0;
}

/* ─── Init ───────────────────────────────────────────────────────────── */

static bool guest_vmm_prepare_images(bool restored_images)
{
    /* Place guest images in RAM */
    size_t kernel_size = _guest_kernel_image_end - _guest_kernel_image;
    size_t dtb_size    = _guest_dtb_image_end - _guest_dtb_image;
    size_t embedded_initrd_size =
        _guest_initrd_image_end - _guest_initrd_image;
    size_t initrd_size = embedded_initrd_size;
    if ((g_guest_profile->flags & AOS_GUEST_PROFILE_INITRD_FROM_MEDIA) != 0u) {
        initrd_size = 0u;
    }
    if (kernel_size > g_guest_profile->kernel_max_bytes ||
        dtb_size > g_guest_profile->dtb_max_bytes ||
        initrd_size > g_guest_profile->initrd_max_bytes) {
        LOG_VMM_ERR("Embedded guest artifact exceeds its profile bound\n");
        return false;
    }

    LOG_VMM("  Kernel: %zu bytes\n", kernel_size);
    LOG_VMM("  DTB:    %zu bytes\n", dtb_size);
    LOG_VMM("  Initrd: %zu bytes\n", initrd_size);
    uint32_t kernel_source_checksum =
        guest_image_checksum(_guest_kernel_image, kernel_size);
    uint32_t dtb_source_checksum =
        guest_image_checksum(_guest_dtb_image, dtb_size);
    uint32_t initrd_source_checksum =
        guest_image_checksum(_guest_initrd_image, initrd_size);
    if (initrd_size > 0u) {
        LOG_VMM("  Initrd source 0x%lx checksum: 0x%x\n",
                (unsigned long)_guest_initrd_image, initrd_source_checksum);
    }

    /*
     * Guest frames are non-device seL4 objects and are already zeroed by
     * Untyped_Retype before this PD can map them. Do not clear the full
     * window again here: under nested TCG that duplicate pass dominates boot.
     */
    LOG_VMM("  Guest RAM zeroed by seL4 retype\n");
    if (initrd_size > 0u) {
        LOG_VMM("  Initrd checksum after guest RAM setup: 0x%x\n",
                guest_image_checksum(_guest_initrd_image, initrd_size));
    }

    aos_guest_boot_images_t images = {
        .kernel = _guest_kernel_image,
        .kernel_size = kernel_size,
        .dtb = _guest_dtb_image,
        .dtb_size = dtb_size,
        .initrd = _guest_initrd_image,
        .initrd_size = initrd_size,
    };
    /* Qualification can boot its last verified restored copy directly. */
    enum aos_guest_boot_error boot_error = AOS_GUEST_BOOT_OK;
    if (!restored_images) boot_error = aos_guest_boot_prepare(
        &g_guest_boot_plan, g_guest_profile, guest_ram_vaddr, &images,
        g_guest_profile->kernel_format == AOS_GUEST_KERNEL_LINUX_IMAGE
            ? linux_setup_images : NULL);
    if (boot_error != AOS_GUEST_BOOT_OK) {
        LOG_VMM_ERR("Failed to initialise guest images\n");
        return false;
    }
    uintptr_t kernel_hva = g_guest_boot_plan.kernel_hva;
    uintptr_t dtb_hva = g_guest_boot_plan.dtb_hva;
    uintptr_t initrd_hva = g_guest_boot_plan.initrd_hva;
    uintptr_t kernel_pc = g_guest_boot_plan.entry_gpa;
    uint32_t initrd_guest_checksum = guest_image_checksum(
        (const void *)initrd_hva, initrd_size);
    uint32_t kernel_guest_checksum =
        guest_image_checksum((const void *)kernel_hva, kernel_size);
    uint32_t dtb_guest_checksum =
        guest_image_checksum((const void *)dtb_hva, dtb_size);
    if (initrd_size > 0u) {
        LOG_VMM("  Initrd guest checksum:  0x%x\n", initrd_guest_checksum);
    }
    LOG_VMM("  Kernel checksums: source=0x%x guest=0x%x\n",
            kernel_source_checksum, kernel_guest_checksum);
    LOG_VMM("  DTB checksums: source=0x%x guest=0x%x\n",
            dtb_source_checksum, dtb_guest_checksum);
    if (initrd_source_checksum != initrd_guest_checksum ||
        kernel_source_checksum != kernel_guest_checksum ||
        dtb_source_checksum != dtb_guest_checksum) {
        LOG_VMM_ERR("Guest image copy checksum mismatch\n");
        return false;
    }

    LOG_VMM("  Kernel entry: 0x%lx\n", (unsigned long)kernel_pc);

    g_guest_kernel_pc = kernel_pc;
    return true;
}

static bool guest_vmm_prepare_interrupts(void)
{
    /* Initialise the virtual GIC driver */
    bool success = virq_controller_init();
    if (!success) {
        LOG_VMM_ERR("Failed to initialise emulated interrupt controller\n");
        return false;
    }

    /* Register PL011 UART MMIO emulation (0x9000000 .. 0x9000FFF).
     * A guest may use PL011 for early console output; serial_pd owns the
     * physical IRQ.  Our handler returns FR=0x90 on reads so the kernel
     * does not spin waiting for TX-empty. */
    if (!fault_register_vm_exception_handler(PL011_BASE, PL011_SIZE,
                                             pl011_fault_handler, NULL)) {
        LOG_VMM_ERR("Failed to register PL011 UART fault handler\n");
        return false;
    }
    if (!virq_register(GUEST_BOOT_VCPU_ID, PL011_UART_IRQ,
                       &pl011_irq_ack, NULL)) {
        LOG_VMM_ERR("Failed to register PL011 UART IRQ\n");
        return false;
    }

    return true;
}

static bool guest_vmm_stage_media(void)
{
    const uintptr_t initrd_hva = g_guest_boot_plan.initrd_hva;
    const size_t embedded_initrd_size = _guest_initrd_image_end - _guest_initrd_image;
    /* Stage profile-selected boot data from agentOS-owned block media. */
    if ((g_guest_profile->flags & AOS_GUEST_PROFILE_INITRD_FROM_MEDIA) != 0u) {
        size_t media_initrd_size = 0u;
        size_t initrd_capacity =
            g_guest_profile->dtb_load_address -
            g_guest_profile->initrd_load_address;
        if (!aos_vmm_virtio_blk_load_iso_file(
            g_guest_profile->media_initrd_path, initrd_hva,
            initrd_capacity,
            &media_initrd_size, guest_vmm_wait_blk_event)) {
            LOG_VMM_ERR("Failed to stage profile initrd from host media\n");
            return false;
        }
        if (media_initrd_size > initrd_capacity ||
            embedded_initrd_size > initrd_capacity - media_initrd_size ||
            media_initrd_size + embedded_initrd_size >
                g_guest_profile->initrd_max_bytes) {
            LOG_VMM_ERR("Profile initrd plus overlay exceeds its bound\n");
            return false;
        }
        if (AGENTOS_GUEST_INITRD_TOTAL_BYTES != 0u &&
            media_initrd_size + embedded_initrd_size !=
                AGENTOS_GUEST_INITRD_TOTAL_BYTES) {
            LOG_VMM_ERR("Profile initrd exact size does not match its checked build metadata\n");
            return false;
        }
        volatile uint8_t *overlay_dest =
            (volatile uint8_t *)(initrd_hva + media_initrd_size);
        const volatile uint8_t *overlay_src =
            (const volatile uint8_t *)_guest_initrd_image;
        for (size_t i = 0u; i < embedded_initrd_size; i++) {
            overlay_dest[i] = overlay_src[i];
        }
        LOG_VMM("Profile initrd ready in guest RAM (%zu media + %zu overlay bytes)\n",
                media_initrd_size, embedded_initrd_size);
    }
    return true;
}

#ifdef AGENTOS_GUEST_SECONDARY
#define ARM_GUEST_OWNER 1u
#else
#define ARM_GUEST_OWNER 0u
#endif
static net_virt_rebind_reply_t reset_net;
static blk_virt_rebind_reply_t reset_block;
static uint32_t reset_adopted;
#ifdef AGENTOS_GUEST_GRAPHICS
static bool reset_graphics_mapped, reset_graphics_commit_attempted;
static bool reset_graphics_exchange(uint32_t op,uint32_t index,fb_rebind_reply_t *reply)
{
    fb_rebind_req_t q={FB_REBIND_VERSION,ARM_GUEST_OWNER,reconstruction.generation,index};
    return aos_fb_virt_rebind_exchange(op,&q,reply);
}
#endif
static bool reset_direct_detach(seL4_CPtr ep,uint32_t op,uint32_t version,
                                uint32_t request_bytes,uint32_t reply_bytes)
{
    uint32_t args[4]={version,ARM_GUEST_OWNER,
        op==SERIAL_VIRT_OP_DETACH ? SERIAL_VIRT_ROLE_VMM : ARM_GUEST_OWNER,ARM_GUEST_OWNER};
    sel4_msg_t request={.opcode=op,.length=request_bytes},reply={0};
    __builtin_memcpy(request.data,args,request_bytes);
    sel4_call(ep,&request,&reply);
    return reply.opcode==SEL4_ERR_OK && reply.length==reply_bytes &&
        msg_u32(&reply,0)==0 && msg_u32(&reply,4)==version;
}
static void reset_retire(void *context)
{
    (void)context;
    g_guest_startable=false;
    guest_started=false;
    serial_attached=false;
    /* No guest has run. Leave RAM/queues intact for backend drain/retirement. */
}
static bool reset_detach(void *context,unsigned backend)
{
    (void)context;
    switch (backend) {
    case AOS_ARM_RECREATE_NET:
        if (reset_adopted & (1u<<backend)) aos_vmm_virtio_net_quiesce();
        return reset_direct_detach(PD_CNODE_SLOT_NET_VIRT_EP,NET_VIRT_OP_DETACH,
            NET_VIRT_CONTRACT_VERSION,sizeof(net_virt_attach_req_t),sizeof(net_virt_attach_reply_t));
    case AOS_ARM_RECREATE_BLK:
        if ((reset_adopted & (1u<<backend)) && !aos_vmm_virtio_blk_quiesce()) return false;
        return reset_direct_detach(PD_CNODE_SLOT_BLK_VIRT_EP,BLK_VIRT_OP_DETACH,
            BLK_VIRT_CONTRACT_VERSION,sizeof(blk_virt_attach_req_t),sizeof(blk_virt_attach_reply_t));
    case AOS_ARM_RECREATE_SERIAL:
        if ((reset_adopted & (1u<<backend)) && !aos_vmm_virtio_console_quiesce()) return false;
        return reset_direct_detach(PD_CNODE_SLOT_SERIAL_VIRT_EP,SERIAL_VIRT_OP_DETACH,
            SERIAL_VIRT_CONTRACT_VERSION,sizeof(serial_virt_attach_req_t),sizeof(serial_virt_attach_reply_t));
#ifdef AGENTOS_GUEST_INPUT
    case AOS_ARM_RECREATE_INPUT:
        if (reset_adopted & (1u<<backend)) aos_vmm_virtio_input_quiesce();
        return aos_input_virt_retire(ARM_GUEST_OWNER,reconstruction.generation);
#endif
#ifdef AGENTOS_GUEST_GRAPHICS
    case AOS_ARM_RECREATE_GRAPHICS: {
        if ((reset_adopted & (1u<<backend)) && !aos_vmm_virtio_gpu_quiesce()) return false;
        fb_rebind_reply_t reply;
        if (!reset_graphics_exchange(FB_REBIND_ABORT,0,&reply)) return false;
        if (reply.status==FB_REBIND_OK) return true;
        if (reply.status!=FB_REBIND_BAD_STATE || !reset_graphics_mapped ||
            !reset_graphics_commit_attempted) return false;
        /* COMMIT may have succeeded before an invalid reply. The mapped
         * queue permits retirement without assuming adapter adoption. */
        aos_fb_region_t *r=(void *)(AOS_FB_SHMEM_VA+ARM_GUEST_OWNER*AOS_FB_CLIENT_STRIDE);
        __atomic_store_n(&r->detach.version,AOS_FB_DETACH_VERSION,__ATOMIC_RELAXED);
        __atomic_store_n(&r->detach.request,1u,__ATOMIC_RELEASE);
        seL4_Signal(PD_CNODE_SLOT_FB_PEER_NOTIFY);
        return __atomic_load_n(&r->detach.ack,__ATOMIC_ACQUIRE)==1u;
    }
#endif
    default: return false;
    }
}
static bool reset_release(void *context,unsigned resource)
{
    (void)context;
    if (resource==AOS_ARM_RELEASE_QUEUES) {
        unsigned count=AOS_GUEST_QUEUE_INPUT;
#ifdef AGENTOS_GUEST_INPUT
        count=AOS_GUEST_QUEUE_POOL_COUNT;
#endif
        for (unsigned i=0;i<count;i++)
            if (seL4_CNode_Revoke(AOS_GUEST_RAM_SELF_CNODE,AOS_GUEST_QUEUE_POOL_BASE+i,
                AOS_GUEST_RAM_CNODE_BITS)!=seL4_NoError) return false;
        return true;
    }
    if (resource==AOS_ARM_RELEASE_GRAPHICS) {
#ifdef AGENTOS_GUEST_GRAPHICS
        for (unsigned i=0;i<AOS_GUEST_GRAPHICS_POOL_COUNT;i++)
            if (seL4_CNode_Revoke(AOS_GUEST_RAM_SELF_CNODE,AOS_GUEST_GRAPHICS_POOL_BASE+i,
                AOS_GUEST_RAM_CNODE_BITS)!=seL4_NoError) return false;
#endif
        return true;
    }
    if (resource==AOS_ARM_RELEASE_EXECUTION) return aos_vmm_guest_execution_release();
    if (resource==AOS_ARM_RELEASE_RAM) {
        aos_vmm_guest_ram_bind(0,0,0);
        return aos_vmm_guest_ram_release(g_guest_profile->ram_size);
    }
    if (resource==AOS_ARM_RELEASE_PAGING) {
        if (!aos_vmm_guest_paging_release()) return false;
        fault_reset_vm_exception_handlers();
        return true;
    }
    return false;
}
static bool reset_step_impl(void *context,aos_arm_recreate_step_t step,uint32_t generation)
{
    (void)context;
    switch (step) {
    case AOS_ARM_RECREATE_PAGING: return aos_vmm_guest_paging_rebuild();
    case AOS_ARM_RECREATE_RAM:
        return aos_vmm_guest_ram_rebuild(g_guest_profile->guest_gpa_base,
            guest_ram_vaddr,g_guest_profile->ram_size);
    case AOS_ARM_RECREATE_EXECUTION: return aos_vmm_guest_execution_rebuild();
    case AOS_ARM_RECREATE_IMAGES: return guest_vmm_prepare_images(false);
    case AOS_ARM_RECREATE_NATIVE_STATE:
        console_tx_head=console_tx_tail=console_tx_count=0;
        console_rx_head=console_rx_tail=console_rx_count=0;
        pl011_rsr_ecr=pl011_ilpr=pl011_ibrd=pl011_fbrd=pl011_lcrh=pl011_imsc=pl011_dmacr=0;
        pl011_cr=PL011_CR_TXE|PL011_CR_RXE; pl011_ifls=0x12u;
        g_guest_time_state=(vcpu_time_state_t){0};
        vmm_register_vcpu(GUEST_BOOT_VCPU_ID,AGENTOS_VMM_VCPU_CAP_BASE+GUEST_BOOT_VCPU_ID,
            AGENTOS_VMM_TCB_CAP_BASE+GUEST_BOOT_VCPU_ID);
        aos_vmm_guest_ram_bind(g_guest_profile->guest_gpa_base,guest_ram_vaddr,g_guest_profile->ram_size);
        return guest_vmm_prepare_interrupts();
    case AOS_ARM_RECREATE_NET_REBIND:
        return aos_net_virt_rebind_with_info(ARM_GUEST_OWNER,generation,&reset_net);
    case AOS_ARM_RECREATE_NET_ADOPT:
        reset_adopted |= 1u<<AOS_ARM_RECREATE_NET;
        return aos_vmm_virtio_net_adopt(ARM_GUEST_OWNER,(void *)AOS_NET_SHMEM_VA,&reset_net);
    case AOS_ARM_RECREATE_BLK_REBIND:
        return aos_blk_virt_rebind_with_info(ARM_GUEST_OWNER,generation,&reset_block);
    case AOS_ARM_RECREATE_BLK_ADOPT:
        reset_adopted |= 1u<<AOS_ARM_RECREATE_BLK;
        return aos_vmm_virtio_blk_adopt(ARM_GUEST_OWNER,(void *)AOS_BLK_SHMEM_VA,&reset_block);
    case AOS_ARM_RECREATE_SERIAL_REBIND:
        return aos_serial_virt_rebind(ARM_GUEST_OWNER,generation);
    case AOS_ARM_RECREATE_CONSOLE:
        serial_endpoint=(aos_serial_endpoint_t){.channel=aos_serial_channel_at(
            AOS_SERIAL_SHMEM_VA+ARM_GUEST_OWNER*AOS_SERIAL_FRAME_SIZE)};
        if (!(g_guest_profile->device_flags & AOS_GUEST_DEVICE_CONSOLE)) return true;
        reset_adopted |= 1u<<AOS_ARM_RECREATE_SERIAL;
        return aos_vmm_virtio_console_recreate();
#ifdef AGENTOS_GUEST_INPUT
    case AOS_ARM_RECREATE_INPUT_REBIND: return aos_input_virt_rebind(ARM_GUEST_OWNER,generation);
    case AOS_ARM_RECREATE_INPUT_ADOPT:
        reset_adopted |= 1u<<AOS_ARM_RECREATE_INPUT;
        return aos_vmm_virtio_input_adopt(ARM_GUEST_OWNER,generation,
            (void *)(AOS_INPUT_SHMEM_VA+ARM_GUEST_OWNER*AOS_INPUT_FRAME_SIZE));
#endif
#ifdef AGENTOS_GUEST_GRAPHICS
    case AOS_ARM_RECREATE_GRAPHICS_STAGE: {
        fb_rebind_reply_t reply;
        for (uint32_t i=0;i<FB_REBIND_FRAMES;i++) {
            if (!reset_graphics_exchange(FB_REBIND_STAGE,i,&reply) || reply.status!=FB_REBIND_OK) return false;
            if (!i) {
                if (!aos_fb_virt_map_queue(ARM_GUEST_OWNER)) return false;
                reset_graphics_mapped=true;
            }
        }
        return true;
    }
    case AOS_ARM_RECREATE_GRAPHICS_COMMIT: {
        fb_rebind_reply_t reply;
        reset_graphics_commit_attempted=true;
        return reset_graphics_exchange(FB_REBIND_COMMIT,0,&reply) && reply.status==FB_REBIND_OK;
    }
    case AOS_ARM_RECREATE_GRAPHICS_ADOPT:
        reset_adopted |= 1u<<AOS_ARM_RECREATE_GRAPHICS;
        return aos_vmm_virtio_gpu_adopt(ARM_GUEST_OWNER,generation,
            (void *)(AOS_FB_SHMEM_VA+ARM_GUEST_OWNER*AOS_FB_CLIENT_STRIDE));
#endif
    case AOS_ARM_RECREATE_MEDIA: return guest_vmm_stage_media();
    default: return false;
    }
}
static bool reset_step(void *context,aos_arm_recreate_step_t step,uint32_t generation)
{
    LOG_VMM("ARM reconstruction: generation=%u step=%u begin\n",generation,(unsigned)step);
    bool success=reset_step_impl(context,step,generation);
    LOG_VMM("ARM reconstruction: generation=%u step=%u result=%s\n",
            generation,(unsigned)step,success ? "ready" : "failed");
    return success;
}
static void reset_publish(void *context)
{
    (void)context;
    guest_teardown=(aos_guest_teardown_t){0};
    serial_attached=true;
    guest_started=false;
    g_guest_startable=true;
    microkit_dbg_puts("guest recreation: fresh ARM objects, images and devices ready\n");
}
static const aos_arm_recreate_ops_t reset_ops={reset_step,reset_publish,reset_retire,reset_detach,reset_release};
static void guest_vmm_reset_cleanup(void)
{
    (void)aos_arm_recreate_cleanup(&reconstruction,&reset_ops,NULL);
}
static bool guest_vmm_reconstruct(void)
{
    LOG_VMM("ARM reconstruction: enter failed=%u execution=%u ram=%u paging=%u started=%u\n",
        (unsigned)reconstruction.failed,(unsigned)guest_teardown.execution_released,
        (unsigned)guest_teardown.ram_released,(unsigned)guest_teardown.paging_released,
        (unsigned)guest_started);
    if (reconstruction.failed) { guest_vmm_reset_cleanup(); return false; }
    if (!guest_teardown.execution_released || !guest_teardown.ram_released ||
        !guest_teardown.paging_released || guest_started) return false;
    uint32_t flags=g_guest_profile->device_flags,enabled=1u<<AOS_ARM_RECREATE_SERIAL;
#ifndef AGENTOS_GUEST_INPUT
    if (flags & AOS_GUEST_DEVICE_INPUT) return false;
#endif
#ifndef AGENTOS_GUEST_GRAPHICS
    if (flags & AOS_GUEST_DEVICE_GPU) return false;
#endif
    if (flags & AOS_GUEST_DEVICE_NET) {
        if (g_guest_profile->network_client!=ARM_GUEST_OWNER) return false;
        enabled |= 1u<<AOS_ARM_RECREATE_NET;
    }
    if (flags & AOS_GUEST_DEVICE_BLOCK) {
        if (g_guest_profile->block_media!=ARM_GUEST_OWNER) return false;
        enabled |= 1u<<AOS_ARM_RECREATE_BLK;
    }
    if (flags & AOS_GUEST_DEVICE_INPUT) enabled |= 1u<<AOS_ARM_RECREATE_INPUT;
    if (flags & AOS_GUEST_DEVICE_GPU) enabled |= 1u<<AOS_ARM_RECREATE_GRAPHICS;
    reset_adopted=0;
#ifdef AGENTOS_GUEST_GRAPHICS
    reset_graphics_mapped=reset_graphics_commit_attempted=false;
#endif
    g_guest_startable=false;
    guest_initializing=reconstruction_active=true;
    bool success=aos_arm_recreate_run(&reconstruction,&reset_ops,NULL,enabled);
    guest_initializing=reconstruction_active=false;
    return success;
}

static bool guest_vmm_reset(void)
{
    if (reconstruction_ready) {
        reconstruction_ready = false;
        return true;
    }
    if (reconstruction.failed || reconstruction_active || reconstruction_pending ||
        !guest_teardown.execution_released || !guest_teardown.ram_released ||
        !guest_teardown.paging_released || guest_started) return false;
    reconstruction_pending = true;
    LOG_VMM("ARM reconstruction: queued after CREATE reply\n");
    /* Return NOT_READY now. Media staging must not hold the caller's reply
     * object or block the entire control chain until an ISO initrd is read. */
    return false;
}

static void guest_vmm_after_rpc_reply(void)
{
    if (reconstruction.failed) { guest_vmm_reset_cleanup(); return; }
    if (!reconstruction_pending) return;
    LOG_VMM("ARM reconstruction: CREATE reply sent; deferred work begins\n");
    reconstruction_pending = false;
    reconstruction_ready = guest_vmm_reconstruct();
}

void init(void)
{
    const uint32_t serial_slot =
#if defined(AGENTOS_GUEST_SECONDARY)
        1u;
#else
        0u;
#endif
    serial_endpoint.channel = aos_serial_channel_at(AOS_SERIAL_SHMEM_VA +
        serial_slot * AOS_SERIAL_FRAME_SIZE);
    serial_attached = serial_virt_client_attach(serial_slot, SERIAL_VIRT_ROLE_VMM);
    if (!serial_attached) {
        LOG_VMM_ERR("serial_virt attach failed; refusing guest start\n");
        return;
    }
    LOG_VMM("serial_virt: VMM attached to isolated queue page\n");
    if ((size_t)(_guest_profile_end - _guest_profile) !=
            sizeof(aos_guest_profile_manifest_t)) {
        LOG_VMM_ERR("Guest profile has the wrong wire size\n");
        return;
    }
    g_guest_profile = (const aos_guest_profile_manifest_t *)_guest_profile;
    if (aos_guest_profile_validate(g_guest_profile) != AOS_GUEST_PROFILE_OK ||
        g_guest_profile->architecture != AOS_GUEST_ARCH_AARCH64 ||
        g_guest_profile->boot_protocol != AOS_GUEST_BOOT_FDT_DIRECT ||
        (g_guest_profile->kernel_format != AOS_GUEST_KERNEL_LINUX_IMAGE &&
         g_guest_profile->kernel_format != AOS_GUEST_KERNEL_RAW)) {
        LOG_VMM_ERR("Guest profile is invalid for the AArch64 direct boot executor\n");
        return;
    }

    /* Initialise per-slot affinity masks to "any core" */
    for (uint8_t i = 0; i < VMM_MAX_SLOTS; i++)
        vmm_affinity[i] = 0xFFFFFFFFu;

    /* In raw seL4 mode (no Microkit), the root task maps guest RAM
     * into this PD's VSpace and leaves guest_ram_vaddr uninitialised (0).
     * Use the fixed convention address as a fallback. */
    if (guest_ram_vaddr == 0u) {
        guest_ram_vaddr = g_guest_profile->vmm_hva_base;
    }

    LOG_VMM("agentOS guest_vmm starting \"guest_vmm\"\n");
    LOG_VMM("  Guest RAM: 0x%lx (%d MB)\n",
            (unsigned long)guest_ram_vaddr,
            (int)(g_guest_profile->ram_size / (1024 * 1024)));

    /* Register VCPU and TCB caps with libvmm before any libvmm call that
     * uses vmm_vcpu_cap() or vmm_tcb_cap().  The raw root task copies the
     * guest execution TCB and VCPU caps into these fixed slots before it
     * starts the guest_vmm PD. */
    vmm_register_vcpu(GUEST_BOOT_VCPU_ID,
                      AGENTOS_VMM_VCPU_CAP_BASE + GUEST_BOOT_VCPU_ID,
                      AGENTOS_VMM_TCB_CAP_BASE  + GUEST_BOOT_VCPU_ID);

    bool restored_images = false;
#ifdef AGENTOS_GUEST_RAM_RECYCLE_TEST
    if (!aos_vmm_guest_ram_recycle_test(g_guest_profile->guest_gpa_base,
            guest_ram_vaddr, g_guest_profile->ram_size, guest_restore_embedded_images_test)) {
        LOG_VMM_ERR("guest RAM recycle: FAIL\n");
        return;
    }
    microkit_dbg_puts("guest RAM recycle: PASS two full overwrite/revoke/rebuild/zero cycles\n");
    microkit_dbg_puts("guest image recycle: embedded artifacts restored byte for byte twice\n");
    restored_images = true;
#endif

    if (!guest_vmm_prepare_images(restored_images) || !guest_vmm_prepare_interrupts()) return;

    /*
     * Complete guest binding protocol (guest_contract.h §3.1) before boot.
     * UART IRQ 33 is no longer registered here — serial_pd owns it.
     */
    guest_vmm_binding_init();

    /*
     * Emulated virtio-net at IPA 0x0A010000 (unmapped; faults here, sDDF pump).
     * Bind guest RAM so descriptor addresses are translated from guest
     * physical addresses to this PD's independently allocated host mapping.
     */
    aos_vmm_guest_ram_bind(g_guest_profile->guest_gpa_base, guest_ram_vaddr,
                           g_guest_profile->ram_size);
    aos_guest_device_ops_t device_ops = {
        .net_init = aos_vmm_virtio_net_init,
        .block_init = aos_vmm_virtio_blk_init,
        .console_init = aos_vmm_virtio_console_init,
#ifdef AGENTOS_GUEST_GRAPHICS
        .gpu_init = aos_vmm_virtio_gpu_init,
#endif
#ifdef AGENTOS_GUEST_INPUT
        .input_init = aos_vmm_virtio_input_init,
#endif
    };
    if (aos_guest_devices_init(g_guest_profile, &device_ops) !=
            AOS_GUEST_BOOT_OK) {
        LOG_VMM_ERR("Failed to initialise profile-selected guest devices\n");
        return;
    }

    if (!guest_vmm_stage_media()) return;
#ifdef AGENTOS_GUEST_IMPORT_TEST
    guest_export_t *result = (void *)EXPORT_VA;
    if (!import_stopped()) {
        __atomic_store_n(&result->valid, IMPORT_FAILED, __ATOMIC_RELEASE);
        for (;;) seL4_Yield();
    }
#ifdef AGENTOS_GUEST_EXECUTE_TEST
#ifdef AGENTOS_GUEST_EL0_TEST
    uint64_t request;
    do {
        request = __atomic_load_n(&result->valid, __ATOMIC_ACQUIRE);
        if (request == IMPORT_EXECUTE || request == IMPORT_RESAMPLE ||
            request == IMPORT_DAMAGE_TIMER) break;
        seL4_Yield();
    } while (true);
    if (request != IMPORT_EXECUTE) {
        /* The first FP readback suspended the unbound TCB. Only the
         * diagnostic FP stub may run before explicit activation. */
        if ((request == IMPORT_DAMAGE_TIMER &&
             seL4_ARM_VCPU_WriteRegs(vmm_vcpu_cap(GUEST_BOOT_VCPU_ID),
                 seL4_VCPUReg_CNTV_CVAL, result->receiver_cval ^ 1)) ||
            !export_suspended_guest(IMPORT_REBASED)) {
            __atomic_store_n(&result->valid, IMPORT_FAILED, __ATOMIC_RELEASE);
            for (;;) seL4_Yield();
        }
    }
#endif
    while (__atomic_load_n(&result->valid, __ATOMIC_ACQUIRE) != IMPORT_EXECUTE)
        seL4_Yield();
#ifdef AGENTOS_RECEIVER_RESUME_RING
    /* The receiver validated this private ring before IMPORT_READY.
     * Keep the lifecycle snapshot, but do not wait for serial IPC
     * between rebasing virtual time and rebinding the guest's SC. */
    serial_log_flush(&g_vmm_log);
    receiver_ring_active = true;
#endif
    vcpu_set_on(GUEST_BOOT_VCPU_ID, true);
    if (!guest_vmm_resume_guest_tcb() ||
        seL4_TCB_Resume(AGENTOS_VMM_TCB_CAP_BASE + GUEST_BOOT_VCPU_ID) != seL4_NoError) {
        __atomic_store_n(&result->valid, IMPORT_FAILED, __ATOMIC_RELEASE);
        for (;;) seL4_Yield();
    }
    guest_started = true;
    g_guest_state = GUEST_STATE_RUNNING;
    memset((void *)EXPORT_DIST_VA, 0, sizeof(rx_trace_t));
    ((rx_trace_t *)EXPORT_DIST_VA)->magic = RX_TRACE_MAGIC;
    record_net_exit(1);
#if defined(AGENTOS_RECEIVER_RING) && !defined(AGENTOS_RECEIVER_RESUME_RING)
    serial_log_flush(&g_vmm_log);
    receiver_ring_active = true;
#endif
    guest_serial_service();
    printf("[import] independent guest activation dispatched\n");
    __atomic_store_n(&result->valid, IMPORT_RUNNING, __ATOMIC_RELEASE);
#else
    /* No fault dispatch, lifecycle BOOT or SC activation in this probe. */
    for (;;) seL4_Yield();
#endif
#else
    g_guest_startable = true;
#if defined(AGENTOS_GUEST_DUAL) || defined(AGENTOS_GUEST_MANAGED_BOOT)
    g_guest_state = GUEST_STATE_READY;
    LOG_VMM("  Profile guest ready; waiting for lifecycle BOOT\n");
#else
    (void)guest_vmm_start_guest();
#endif
#endif

    /* Initialise GPU shared memory channel (consumer role — receives from seL4 PDs) */
    if (gpu_tensor_buf_vaddr) {
        gpu_shmem_init(gpu_tensor_buf_vaddr, GPU_SHMEM_BUF_SIZE,
                       GPU_SHMEM_ROLE_CONSUMER);
        if (gpu_shmem_valid()) {
            gpu_shmem_ready = true;
            LOG_VMM("  GPU shmem ring initialised (64MB, depth=%d)\n",
                    GPU_SHMEM_RING_DEPTH);
        } else {
            LOG_VMM_ERR("GPU shmem ring validation failed\n");
        }
    }

    /* Notify controller that VMM is ready */
    if (g_controller_ntfn_cap) seL4_Signal(g_controller_ntfn_cap);
}

/* ─── Notification Handler ───────────────────────────────────────────── */

/*
 * notified — handle incoming notifications.
 *
 * Host IRQs terminate in driver PDs. Emulated virtio injects guest IRQs from
 * its MMIO/backend paths, so this handler receives only VMM control events.
 */
static void guest_vmm_notified(seL4_Word badge)
{
    if (reconstruction.failed) { guest_vmm_reset_cleanup(); return; }
    if (badge & NET_VIRT_VMM_WAKE_BADGE) {
        if (g_guest_state == GUEST_STATE_RUNNING) {
            aos_vmm_virtio_net_rx_ready();
#ifdef AGENTOS_GUEST_EXECUTE_TEST
            record_net_exit(2);
#endif
        }
        badge &= ~NET_VIRT_VMM_WAKE_BADGE;
        if (!badge) return;
    }
#ifdef AGENTOS_GUEST_INPUT
    if (badge & AOS_INPUT_VMM_WAKE_BADGE) {
        if (g_guest_state == GUEST_STATE_RUNNING) aos_vmm_virtio_input_drain();
        badge &= ~AOS_INPUT_VMM_WAKE_BADGE;
        if (!badge) return;
    }
#endif
    if (badge & BLK_VIRT_VMM_WAKE_BADGE) {
        if (g_guest_state == GUEST_STATE_RUNNING ||
            g_guest_state == GUEST_STATE_DESTROYING)
            aos_vmm_virtio_blk_resp_ready();
        badge &= ~BLK_VIRT_VMM_WAKE_BADGE;
        if (!badge) return;
    }
    if (badge & SERIAL_VIRT_VMM_WAKE_BADGE) {
        guest_serial_service();
        badge &= ~SERIAL_VIRT_VMM_WAKE_BADGE;
        if (!badge) return;
    }
    switch (badge) {
    case CONTROLLER_CH: {
        /*
         * Controller sent us a notification. This is the agent-to-guest
         * bridge channel. For now, we just log it. Future: read a command
         * from shared memory and forward to the guest via virtIO console.
         */
        LOG_VMM("Received notification from controller (agent bridge)\n");
        break;
    }

    case GPU_SHMEM_NOTIFY_IN_CH: {
        /*
         * A seL4 PD (controller, worker, swap_slot) has enqueued a tensor
         * descriptor in the GPU shared memory ring.  Drain all pending
         * descriptors and forward each to the guest via a virtIO console
         * write. A guest-side driver may consume these notifications.
         *
         * In this VMM implementation we relay notifications using the
         * guest's virtIO console injection path.  A production system
         * would use a dedicated virtIO device or MMIO doorbell.
         */
        if (!gpu_shmem_ready) {
            LOG_VMM_ERR("GPU shmem notify received but ring not ready\n");
            break;
        }

        gpu_tensor_desc_t desc;
        int dispatched = 0;
        while (gpu_shmem_dequeue(&desc)) {
            LOG_VMM("GPU tensor ready: op=%d dtype=%d seq=%u\n",
                    (int)desc.op, (int)desc.dtype, (unsigned)desc.seq);
            /*
             * In a full implementation this would write a descriptor
             * notification into the guest's virtIO console or a dedicated
             * virtIO GPU device.  For this prototype we log the event;
             * a guest driver may poll the shared MR after receiving an IRQ
             * injected via virq_inject() (see DESIGN.md §GPU-shmem).
             */
            dispatched++;
        }

        if (dispatched > 0) {
            LOG_VMM("GPU shmem: dequeued %d tensor descriptor(s)\n",
                    dispatched);
            /* TODO: allocate a dedicated GPU shmem virtual IRQ number.
             * Until then, GPU tensor notifications are dropped here. */
        }
        break;
    }

    case GPU_SHMEM_NOTIFY_OUT_CH: {
        /*
         * The guest has completed a GPU operation and written a result
         * descriptor back into the result ring.  Notify the originating
         * seL4 PD (controller) so it can dequeue the result.
         */
        if (gpu_shmem_ready) {
            LOG_VMM("GPU shmem: result ready — notifying controller\n");
            if (g_controller_ntfn_cap) seL4_Signal(g_controller_ntfn_cap);
        }
        break;
    }

    default:
        LOG_VMM("Unexpected notification on badge 0x%lx\n", (unsigned long)badge);
        break;
    }
}

/* ─── Fault Handler ──────────────────────────────────────────────────── */

/*
 * After init, the VMM's main job is fault handling. When the guest causes
 * an exception (MMIO access to unpassthroughed device, etc.), it arrives here.
 * libvmm's fault_handle() deals with GIC emulation and other traps.
 *
 * UART MMIO emulation (guest_contract.h compliance):
 *   The guest's virtual_machine no longer maps the physical UART at 0x9000000.
 *   Guest accesses to that range now fault here instead of going to hardware.
 *
 *   Full implementation (Phase 3d follow-on):
 *     1. Decode fault address and access type (read/write) from msginfo.
 *     2. Write path: copy DR byte to serial_shmem, send MSG_SERIAL_WRITE on
 *        SERIAL_PD_CH, reply with UART_FR_TXFE so the guest continues.
 *     3. Read path: send MSG_SERIAL_READ on SERIAL_PD_CH, return DR byte.
 *     4. Track a virtual UART_FR register for TXFF/RXFE guest polling.
 *
 *   Compliance skeleton: accept the fault silently; guest console output is
 *   dropped until the full proxy is wired.  The guest still boots because
 *   early serial writes do not require a response.
 */
static seL4_MessageInfo_t guest_vmm_fault(seL4_Word badge,
                                          seL4_MessageInfo_t msginfo)
{
    seL4_Word fault_mrs[seL4_MsgMaxLength];
    seL4_Word fault_length = seL4_MessageInfo_get_length(msginfo);

    if (fault_length > seL4_MsgMaxLength) {
        fault_length = seL4_MsgMaxLength;
    }
    /*
     * serial_log uses a synchronous seL4 call and therefore shares this
     * thread's IPC buffer. Preserve the incoming fault payload before any
     * diagnostic output, then restore it for libvmm's fault decoder.
     */
    for (seL4_Word i = 0u; i < fault_length; i++) {
        fault_mrs[i] = seL4_GetMR((int)i);
    }

    /* Bit 62 is the Microkit VCPU-fault flag when present. Unbadged
     * deliveries (guest TCB fault handler = VMM listen EP) are vCPU 0. */
    size_t vcpu_id = badge & ~VMM_FAULT_BADGE_FLAG;
    seL4_Word label = seL4_MessageInfo_get_label(msginfo);

    /* Keep the architectural virtual timer level coherent across WFI for
     * every AArch64 direct-boot guest. This is an architecture rule, not a
     * guest personality hook. */
    if (label == seL4_Fault_VCPUFault) {
        uint64_t hsr = fault_mrs[seL4_VCPUFault_HSR];
        uint64_t exception_class = (hsr >> 26) & 0x3fu;
        if (exception_class == 0x01u) {
            seL4_Word timer_ctl =
                vmm_vcpu_arm_read_reg(vcpu_id, seL4_VCPUReg_CNTV_CTL);
            aos_vtimer_action_t action = aos_vtimer_wfi_action(
                timer_ctl, vgic_irq_is_pending(vcpu_id, GUEST_VTIMER_IRQ),
                vgic_irq_is_inflight(vcpu_id, GUEST_VTIMER_IRQ));
            if (action == AOS_VTIMER_INJECT) {
                (void)virq_inject_vcpu(vcpu_id, GUEST_VTIMER_IRQ);
            } else if (action == AOS_VTIMER_REARM_VPPI) {
                vmm_vcpu_arm_ack_vppi(vcpu_id, GUEST_VTIMER_IRQ);
            }
        }
    }

    for (seL4_Word i = 0u; i < fault_length; i++) {
        seL4_SetMR((int)i, fault_mrs[i]);
    }
#ifdef AGENTOS_GUEST_EXECUTE_TEST
    bool net_eoi = label == seL4_Fault_VGICMaintenance &&
        fault_length > seL4_VGICMaintenance_IDX &&
        fault_mrs[seL4_VGICMaintenance_IDX] < NUM_LIST_REGS &&
        vgic.vgic_vcpu[0].lr_shadow[fault_mrs[seL4_VGICMaintenance_IDX]].virq == AOS_VIRTIO_NET_VIRQ;
#endif
#ifdef AOS_SOURCE_TIMER_HINT
    /* Inspect the old slot before libvmm handles the EOI and reuses it. */
    bool timer_eoi = timer_retry_armed && vcpu_id == GUEST_BOOT_VCPU_ID &&
        label == seL4_Fault_VGICMaintenance && fault_length > seL4_VGICMaintenance_IDX &&
        fault_mrs[seL4_VGICMaintenance_IDX] < NUM_LIST_REGS &&
        vgic.vgic_vcpu[0].lr_shadow[fault_mrs[seL4_VGICMaintenance_IDX]].virq == GUEST_VTIMER_IRQ;
#endif
    bool success = fault_handle(vcpu_id, msginfo);
#ifdef AOS_SOURCE_TIMER_HINT
    if (success && timer_eoi) {
        timer_retry_armed = false;
        timer_retry_publish(timer_retry_generation);
    }
#endif
    if (!success) {
        LOG_VMM_ERR("fault_handle failed label=0x%lx\n", (unsigned long)label);
    }
    (void)success;
    /* Guest virtio-net QueueNotify is an MMIO fault; pump sDDF → RX virtq. */
    aos_vmm_virtio_net_after_fault();
#ifdef AGENTOS_GUEST_EXECUTE_TEST
    record_net_exit(net_eoi ? 3 : 0);
#endif
    aos_vmm_virtio_blk_after_fault();
    aos_vmm_virtio_console_after_fault();
#ifdef AGENTOS_GUEST_INPUT
    aos_vmm_virtio_input_drain();
#endif
    guest_serial_service();
    /* UART MMIO fault compliance stub — silently accept, guest continues. */
    return seL4_MessageInfo_new(0, 0, 0, 0);
}

/* ─── Main loop ─────────────────────────────────────────────────────────── */

/*
 * agentOS root-task CNode layout:
 *   my_ep:             passed in x0 by pd_entry.c
 *   AGENTOS_IPC_REPLY_CAP: reserved MCS reply object slot
 */
#include <platform/vmm_isolation_probe.h>
#ifdef AGENTOS_VIRT_AUTHORITY_PROBE
#include "tests/harness/virtualizer_authority_probe.h"
#endif

void guest_vmm_main(seL4_CPtr ep, seL4_CPtr reply_cap)
{
    /* Pin the mapped IPC page before libvmm inlines
     * seL4_TCB_WriteRegisters (38 MRs through seL4_GetIPCBuffer). pd_entry
     * also assigns the global; this call is the one that must not be skipped. */
    seL4_SetIPCBuffer((seL4_IPCBuffer *)0x10000000UL);
#ifdef AGENTOS_VIRT_AUTHORITY_PROBE
    virtualizer_authority_probe();
#endif

#ifdef AOS_VMM_ISOLATION_PROBE
    /* Test image: first prove our client frame is writable, then deliberately
     * fault on a foreign frame. Root checks the badged fault and address. */
    volatile uint32_t *own = (volatile uint32_t *)AOS_VMM_PROBE_OWN_ADDRESS;
    *own = 0xa051a7eu;
    if (*own != 0xa051a7eu) {
        for (;;) seL4_Yield();
    }
    volatile uint32_t *foreign = (volatile uint32_t *)AOS_VMM_PROBE_ADDRESS;
    if (AOS_VMM_PROBE_WRITE) *foreign = 0xbad;
    else (void)*foreign;
    /* Reaching here is failure. Never boot a guest from a probe image. */
    for (;;) seL4_Yield();
#endif

    g_vmm_listen_ep = ep;
    /* Run init() — sets up guest images, GIC, virtio IRQs, starts guest */
    init();
    guest_initializing = false;

    const aos_guest_vmm_loop_ops_t loop_ops = {
        .guest_state = &g_guest_state,
        .rpc = guest_vmm_rpc,
        .fault = guest_vmm_fault,
        .notified = guest_vmm_notified,
        .net_rx_ready = aos_vmm_virtio_net_rx_ready,
        .blk_resp_ready = aos_vmm_virtio_blk_resp_ready,
        .after_rpc_reply = guest_vmm_after_rpc_reply,
    };
    aos_guest_vmm_loop(ep, reply_cap, &loop_ops);
}

void pd_main(seL4_CPtr my_ep, seL4_CPtr ns_ep)
{
    (void)ns_ep;
    guest_vmm_main(my_ep, AGENTOS_IPC_REPLY_CAP);
}

#endif /* ARCH_AARCH64 && !GUEST_VMM_NATIVE_STUB */
