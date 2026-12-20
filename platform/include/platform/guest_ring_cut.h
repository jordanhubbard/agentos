#pragma once
#include <stdint.h>
#include <stdbool.h>
#include <libvmm/virtio/virtq.h>

/* One private, stopped, single-vCPU image only. Five split queues have
 * three metadata spans each. Only net and console RX can own buffers. */
#define AOS_CUT_MAX_QUEUE 128u
#define AOS_CUT_METADATA 15u
typedef struct {
    struct { uint64_t start, end; } spans[AOS_CUT_METADATA + 2 * AOS_CUT_MAX_QUEUE];
    unsigned count;
} aos_ring_cut_t;

static inline bool aos_cut_span(aos_ring_cut_t *cut, uint64_t base, uint64_t size,
                                uint64_t addr, uint64_t len)
{
    if (cut->count >= sizeof(cut->spans) / sizeof(cut->spans[0]) ||
        addr < base || !len || len > size || addr - base > size - len) return false;
    uint64_t start = addr - base;
    for (unsigned i = 0; i < cut->count; ++i)
        if (start < cut->spans[i].end && start + len > cut->spans[i].start) return false;
    cut->spans[cut->count].start = start;
    cut->spans[cut->count++].end = start + len;
    return true;
}

/* Caller has validated all table spans and frozen the backing memory.
 * Discard the entire cut on any error. Never walk a live guest this way. */
static inline bool aos_cut_rx(aos_ring_cut_t *cut, uint64_t base, uint64_t size,
                              const struct virtq_desc *desc, const struct virtq_avail *avail,
                              unsigned n, uint16_t last)
{
    bool owned[AOS_CUT_MAX_QUEUE] = {false};
    uint16_t pending = (uint16_t)(avail->idx - last);
    if (!n || n > AOS_CUT_MAX_QUEUE || (n & (n - 1)) || pending > n) return false;
    for (unsigned i = 0; i < pending; ++i) {
        unsigned index = avail->ring[(last + i) % n];
        for (;;) {
            if (index >= n || owned[index]) return false;
            owned[index] = true;
            const struct virtq_desc *d = &desc[index];
            if ((d->flags & ~VIRTQ_DESC_F_NEXT) != VIRTQ_DESC_F_WRITE ||
                !aos_cut_span(cut, base, size, d->addr, d->len)) return false;
            if (!(d->flags & VIRTQ_DESC_F_NEXT)) break;
            index = d->next;
        }
    }
    return true;
}
