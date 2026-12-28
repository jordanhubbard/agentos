#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <libvmm/virtio/gpa.h>
#include <libvmm/virtio/config.h>
#include <platform/virtio_net_rx_accounting.h>

static uint8_t guest[256], packet[32];
static unsigned interrupts;
void vmm_notify(seL4_CPtr cap) { (void)cap; assert(0); }
static bool busy;
static bool in_slot(int irq) { assert(irq == 52); return busy; }
bool virq_inject(int irq) { assert(irq == 52); ++interrupts; return true; }
static void *translate(uint64_t gpa, size_t size)
{
    return gpa <= sizeof(guest) && size <= sizeof(guest) - gpa ? guest + gpa : NULL;
}
int main(void)
{
    struct virtio_net_device net = {0};
    net.virtio_device.device_data = &net;
    net.virtio_device.vqs = net.vqs;
    net.virtio_device.virq = 52;
    net.rx_data = packet;
    net_queue_t *freeq = calloc(1, sizeof(*freeq) + 8 * sizeof(net_buff_desc_t));
    net_queue_t *active = calloc(1, sizeof(*active) + 8 * sizeof(net_buff_desc_t));
    assert(freeq && active);
    net_queue_init(&net.rx, freeq, active, 8);
    struct virtq *vq = &net.vqs[0].virtq;
    vq->num = 8;
    vq->desc = calloc(8, sizeof(*vq->desc));
    vq->avail = calloc(1, sizeof(*vq->avail) + 8 * sizeof(uint16_t));
    vq->used = calloc(1, sizeof(*vq->used) + 8 * sizeof(struct virtq_used_elem));
    assert(vq->desc && vq->avail && vq->used);
    vq->desc[0] = (struct virtq_desc){.addr=64, .len=128, .flags=VIRTQ_DESC_F_WRITE};
    memset(guest, 0xa5, sizeof(guest));
    memset(packet, 0x3c, sizeof(packet));
    virtio_gpa_set_translate(translate);
    net_buff_desc_t buffer = {.io_or_offset=0, .len=sizeof(packet)};
    assert(net_enqueue_active(&net.rx, buffer) == 0);
    for (unsigned i = 0; i < 8; ++i)
        assert(aos_virtio_net_rx_completed(&net) == 0 && net_queue_length(active) == 1);
    net.virtio_device.regs.Status = VIRTIO_CONFIG_S_DRIVER_OK | VIRTIO_CONFIG_S_FEATURES_OK;
    assert(aos_virtio_net_rx_completed(&net) == 0 && net_queue_length(active) == 1);
    net.vqs[0].ready = true;
    /* No guest buffers: the backend drops the packet, never a completion. */
    assert(aos_virtio_net_rx_completed(&net) == 0 && net_queue_empty_active(&net.rx));
    assert(!interrupts && guest[64] == 0xa5 && vq->used->idx == 0);
    for (unsigned wrap = 0; wrap < 2; ++wrap) {
        assert(net_dequeue_free(&net.rx, &buffer) == 0);
        buffer.len = sizeof(packet);
        assert(net_enqueue_active(&net.rx, buffer) == 0);
        uint16_t before = wrap ? UINT16_MAX : 0;
        net.vqs[0].last_idx = before;
        vq->used->idx = before;
        vq->avail->ring[before % 8] = 0;
        vq->avail->idx = (uint16_t)(before + 1);
        assert(aos_virtio_net_rx_completed(&net) == 1);
        assert(vq->used->idx == (uint16_t)(before + 1));
        assert(vq->used->ring[before % 8].len == sizeof(struct virtio_net_hdr_mrg_rxbuf) + sizeof(packet));
        assert(memcmp(guest + 64 + sizeof(struct virtio_net_hdr_mrg_rxbuf), packet, sizeof(packet)) == 0);
        assert(aos_virtio_net_rx_completed(&net) == 0 && interrupts == wrap + 1);
    }
    /* Two completions while the old level is outstanding, including
     * after an MMIO ACK. A carrier change must survive a queue IRQ. */
    net.virtio_device.transport_type = VIRTIO_TRANSPORT_MMIO;
    net.virtio_device.transport.mmio.irq_inflight = in_slot;
    net.virtio_device.regs.InterruptStatus = 2;
    for (unsigned i = 0; i < 3; ++i) {
        assert(net_dequeue_free(&net.rx, &buffer) == 0);
        buffer.len = sizeof(packet);
        assert(net_enqueue_active(&net.rx, buffer) == 0);
        vq->avail->ring[i] = 0;
        vq->avail->idx = i + 1;
        busy = i < 2;
        if (i) net.virtio_device.regs.InterruptStatus = 0;
        assert(aos_virtio_net_rx_completed(&net) == 1);
        assert(vq->used->idx == i + 1 && interrupts == (busy ? 2u : 3u));
        assert(net.virtio_device.regs.InterruptStatus == (i ? 1u : 3u));
    }
    assert(net_dequeue_free(&net.rx, &buffer) == 0);
    buffer.len = sizeof(packet);
    assert(net_enqueue_active(&net.rx, buffer) == 0);
    net.quiesced = true;
    assert(aos_virtio_net_rx_completed(&net) == 0 && net_queue_length(active) == 1);

    /* Two guest packets and a single backend buffer. Do not retire
     * the second packet until net_virt has returned the first buffer. */
    net.quiesced = false;
    net.tx_backpressure = true;
    net.tx_data = packet;
    freeq->head = freeq->tail = active->head = active->tail = 0;
    net_queue_init(&net.tx, freeq, active, 1);
    net.vqs[1].virtq = *vq;
    net.vqs[1].ready = true;
    net.vqs[1].last_idx = vq->used->idx = UINT16_MAX;
    vq->avail->idx = 1;
    vq->avail->ring[7] = 0;
    vq->avail->ring[0] = 1;
    const size_t hdr = sizeof(struct virtio_net_hdr_mrg_rxbuf);
    for (unsigned i = 0; i < 2; i++) {
        vq->desc[i] = (struct virtq_desc){.addr=64*i, .len=hdr+1};
        guest[64*i+hdr] = 42+i;
    }
    buffer = (net_buff_desc_t){0};
    assert(net_enqueue_free(&net.tx, buffer) == 0);
    assert(virtio_net_handle_tx(&net));
    assert(net.tx_pending && net_require_signal_free(&net.tx));
    assert(net.vqs[1].last_idx == 0 && vq->used->idx == 0 && packet[0] == 42);
    assert(virtio_net_handle_tx(&net) && vq->used->idx == 0);
    assert(net_dequeue_active(&net.tx, &buffer) == 0 && buffer.len == 1);
    assert(virtio_net_handle_tx(&net) && net.tx_pending && packet[0] == 42);
    assert(net_enqueue_free(&net.tx, buffer) == 0);
    assert(virtio_net_handle_tx(&net));
    assert(!net.tx_pending && !net_require_signal_free(&net.tx));
    assert(net.vqs[1].last_idx == 1 && vq->used->idx == 1 && packet[0] == 43);
    assert(net_dequeue_active(&net.tx, &buffer) == 0 && buffer.len == 1);
    assert(virtio_net_handle_tx(&net) && net_queue_empty_active(&net.tx));
    vq->avail->idx = 2;
    assert(virtio_net_handle_tx(&net) && net.tx_pending);
    virtio_net_quiesce(&net);
    assert(!net.tx_pending && !net_require_signal_free(&net.tx));
    assert(!virtio_net_handle_tx(&net) && vq->used->idx == 1);
    puts("PASS: TX backpressure preserves ordering across wrap, retry and quiesce");
    free(vq->desc); free(vq->avail); free(vq->used); free(freeq); free(active);
    puts("PASS: RX accounting counts published guest chains, excludes backlog/drops and handles wrap");
}
