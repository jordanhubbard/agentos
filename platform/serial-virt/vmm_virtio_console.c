/*
 * Guest-facing virtio-console backed by sDDF serial byte queues.
 *
 * The physical UART remains owned by serial_pd. A bounded VMM endpoint
 * adapter connects these device-local queues to the separate serial_virt PD.
 */

#include <libvmm/util/util.h>
#include <libvmm/virtio/config.h>
#include <libvmm/virtio/console.h>
#include <sddf/serial/queue.h>
#include <platform/serial_layout.h>
#include <platform/vmm_virtio_console.h>

static struct virtio_console_device g_aos_console;
static serial_queue_t               g_rx_queue;
static serial_queue_t               g_tx_queue;
static serial_queue_handle_t        g_rx;
static serial_queue_handle_t        g_tx;
static char                         g_rx_data[AOS_SERIAL_RX_CAPACITY];
static char                         g_tx_data[AOS_SERIAL_TX_CAPACITY];
static int                          g_ready;
static int                          g_probed;
static int                          g_driver_ok;
static int                          g_tx_pumped;
static int                          g_rx_pumped;
static uintptr_t                    g_guest_base;
static unsigned                     g_virq;
static bool                         g_recreate_pending;

static void zero_bytes(void *ptr, uint32_t size)
{
    uint8_t *p = (uint8_t *)ptr;
    while (size-- > 0u) {
        *p++ = 0u;
    }
}

bool aos_vmm_virtio_console_init_at(uintptr_t guest_base, unsigned virq)
{
    if (g_ready || !guest_base || (guest_base & (AOS_VIRTIO_CONSOLE_MMIO_SIZE-1u)))
        return false;
    zero_bytes(&g_aos_console, (uint32_t)sizeof(g_aos_console));
    zero_bytes(&g_rx_queue, (uint32_t)sizeof(g_rx_queue));
    zero_bytes(&g_tx_queue, (uint32_t)sizeof(g_tx_queue));
    zero_bytes(g_rx_data, (uint32_t)sizeof(g_rx_data));
    zero_bytes(g_tx_data, (uint32_t)sizeof(g_tx_data));

    serial_queue_init(&g_rx, &g_rx_queue, AOS_SERIAL_RX_CAPACITY, g_rx_data);
    serial_queue_init(&g_tx, &g_tx_queue, AOS_SERIAL_TX_CAPACITY, g_tx_data);

    /*
     * QueueNotify drives device-local TX. The VMM endpoint adapter exports
     * it to shared queues and signals serial_virt with a persistent wakeup.
     */
    g_tx_queue.producer_signalled = 1u;
    g_rx_queue.producer_signalled = 1u;

    if (!virtio_mmio_console_init(&g_aos_console,
                                  guest_base,
                                  AOS_VIRTIO_CONSOLE_MMIO_SIZE,
                                  virq,
                                  &g_rx, &g_tx, 0)) {
        LOG_VMM_ERR("emulated virtio-console: init failed\n");
        return false;
    }

    g_ready = 1;
    g_recreate_pending = false;
    g_guest_base = guest_base;
    g_virq = virq;
    LOG_VMM("emulated virtio-console IPA 0x%lx IRQ %u (sDDF serial queues)\n",
            (unsigned long)g_guest_base, g_virq);
    return true;
}

bool aos_vmm_virtio_console_recreate(void)
{
    if (!g_guest_base || (!g_recreate_pending &&
        (!g_ready || !g_aos_console.quiesced))) return false;
    g_recreate_pending = true;
    g_ready = 0;
    g_probed = g_driver_ok = g_tx_pumped = g_rx_pumped = 0;
    return aos_vmm_virtio_console_init_at(g_guest_base, g_virq);
}

void aos_vmm_virtio_console_init(void)
{
    (void)aos_vmm_virtio_console_init_at(AOS_VIRTIO_CONSOLE_GUEST_IPA,
                                       AOS_VIRTIO_CONSOLE_VIRQ);
}

void aos_vmm_virtio_console_after_fault(void)
{
    uint32_t status;

    if (!g_ready) {
        return;
    }

    status = g_aos_console.virtio_device.regs.Status;
    if (!g_probed && (status & VIRTIO_CONFIG_S_ACKNOWLEDGE)) {
        g_probed = 1;
        LOG_VMM("emulated virtio-console: guest probed IPA 0x%lx (status=0x%x)\n",
                (unsigned long)g_guest_base,
                (unsigned)status);
    }
    if (!g_driver_ok && (status & VIRTIO_CONFIG_S_DRIVER_OK)) {
        g_driver_ok = 1;
        LOG_VMM("emulated virtio-console: guest DRIVER_OK virq %u\n",
                g_virq);
    }

    (void)virtio_console_handle_rx(&g_aos_console);
}

bool aos_vmm_virtio_console_driver_ready(void)
{
    return g_ready && !g_aos_console.quiescing &&
        (g_aos_console.virtio_device.regs.Status & VIRTIO_CONFIG_S_DRIVER_OK) != 0;
}

bool aos_vmm_virtio_console_tx_active(void)
{
    return aos_vmm_virtio_console_driver_ready() && g_tx_pumped;
}

bool aos_vmm_virtio_console_quiesce(void)
{
    return !g_ready || virtio_console_quiesce(&g_aos_console);
}

uint32_t aos_vmm_virtio_console_drain_tx(uint8_t *dst, uint32_t max)
{
    uint32_t n = 0u;
    char byte;

    if (!g_ready || dst == NULL) {
        return 0u;
    }
    while (n < max && serial_dequeue(&g_tx, &byte) == 0) {
        dst[n++] = (uint8_t)byte;
    }
    /* Retain pending descriptors while full, then retry when space returns.
     * No second guest QueueNotify is required for an already-published head. */
    (void)virtio_console_handle_pending_tx(&g_aos_console);
    if (!g_tx_pumped && n > 0u) {
        g_tx_pumped = 1;
        LOG_VMM("emulated virtio-console: pumped %u byte(s) guest->serial_virt\n",
                (unsigned)n);
    }
    return n;
}

bool aos_vmm_virtio_console_push_rx(uint8_t byte)
{
    return aos_vmm_virtio_console_push_rx_bytes(&byte, 1u);
}

bool aos_vmm_virtio_console_push_rx_bytes(const uint8_t *bytes, uint32_t len)
{
    if (!aos_vmm_virtio_console_driver_ready() || bytes == 0 || len == 0u) {
        return false;
    }
    /*
     * A prior enqueue can fill the bounded ingress queue before the guest
     * replenishes its RX descriptors.  Pump first so a retry can observe and
     * use those new descriptors; returning on capacity before this call turns
     * temporary backpressure into a permanent full queue.
     */
    if (!virtio_console_handle_rx(&g_aos_console)) {
        return false;
    }
    if (len > g_rx.capacity - serial_queue_length_producer(&g_rx)) {
        return false;
    }
    for (uint32_t i = 0u; i < len; i++) {
        if (serial_enqueue(&g_rx, (char)bytes[i]) != 0) {
            return false;
        }
    }
    /*
     * Successful enqueue transfers ownership to this device.  Delivery is
     * asynchronous: after_fault() pumps again when the guest posts buffers.
     * A delivery fault must not make the caller resend bytes already queued.
     */
    bool delivered = virtio_console_handle_rx(&g_aos_console);
    if (!delivered) {
        LOG_VMM_ERR("emulated virtio-console: queued input delivery failed\n");
    } else if (!g_rx_pumped) {
        g_rx_pumped = 1;
        LOG_VMM("emulated virtio-console: pumped input serial_virt->guest\n");
    }
    return true;
}

#ifdef AGENTOS_GUEST_EXPORT_TEST
#include "contracts/guest_export.h"
struct virtio_device *export_console(void)
{
#if defined(AGENTOS_GUEST_EL0_TEST) && !defined(AGENTOS_GUEST_IMPORT_TEST)
    __atomic_store_n((uint64_t *)EXPORT_CONSOLE_COALESCED_VA,
                     g_aos_console.coalesced_irqs, __ATOMIC_RELEASE);
#endif
    /* No private bytes or partially consumed chains in this cut. */
    if (!g_ready || g_aos_console.quiescing || g_aos_console.tx_progress.active ||
        g_aos_console.tx_progress.failed || g_aos_console.rx_progress.failed ||
        g_aos_console.rx_progress.used != g_aos_console.vqs[RX_QUEUE].last_idx ||
        serial_queue_length_producer(&g_rx) || serial_queue_length_producer(&g_tx))
        return NULL;
    return &g_aos_console.virtio_device;
}

void import_console_cursor(uint16_t used)
{
    /* The next libvmm RX pump checks this private cursor against used->idx. */
    g_aos_console.rx_progress.used = used;
#ifdef AGENTOS_GUEST_EXECUTE_TEST
    /* The isolated Buildroot execution profile requires an already active
     * hvc0 shell. Route its first input through virtio, not early PL011. */
    g_tx_pumped = 1;
#endif
}
#endif
