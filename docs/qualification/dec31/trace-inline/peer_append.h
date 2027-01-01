// SPDX-License-Identifier: BSD-2-Clause
#include <platform/log_ring.h>

/* Only for the 19-byte paired peer record. Leave wrap and partial
 * writes with the ordinary writer. This PD is the sole producer. */
static inline uint32_t peer_append(aos_log_ring_t *ring, const char *record)
{
    if (!ring || !record || ring->magic != AOS_LOG_MAGIC) return 0;
    uint32_t head = __atomic_load_n(&ring->head, __ATOMIC_RELAXED);
    uint32_t tail = __atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE);
    if (head > AOS_LOG_DATA - 19u || tail >= AOS_LOG_DATA ||
        (tail > head ? tail : tail + AOS_LOG_DATA) - head <= 19u)
        return aos_log_ring_append(ring, record, 19u);

    _Static_assert(offsetof(aos_log_ring_t, data) % 4 == 0 &&
                   _Alignof(aos_log_ring_t) >= 4, "word-aligned data");
    uint8_t *dst = ring->data + head;
    /* Constant offsets let the compiler fold known parts of the event
     * without shifting across source words. All copies are disjoint. */
#if __has_builtin(__builtin_memcpy_inline)
#define PEER_BODY __builtin_memcpy_inline
#else
#define PEER_BODY __builtin_memcpy
#endif
#define PEER_COPY(p) case p: { \
    __builtin_memcpy(dst, record, p); \
    PEER_BODY(__builtin_assume_aligned(dst + p, 4), record + p, 16); \
    __builtin_memcpy(dst + p + 16, record + p + 16, 3 - p); \
    break; \
}
    switch ((0u - head) & 3u) {
        PEER_COPY(0)
        PEER_COPY(1)
        PEER_COPY(2)
        PEER_COPY(3)
    }
#undef PEER_COPY
#undef PEER_BODY
    head += 19u;
    __atomic_store_n(&ring->head, head == AOS_LOG_DATA ? 0u : head, __ATOMIC_RELEASE);
    return 19u;
}
