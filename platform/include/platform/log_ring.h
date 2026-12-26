#ifndef AOS_LOG_RING_H
#define AOS_LOG_RING_H
#include <stdint.h>
#include <stddef.h>
#define AOS_LOG_MAGIC UINT32_C(0xc0de4d55)
#define AOS_LOG_CONFIG_MAGIC UINT32_C(0x4c4f4732)
#define AOS_LOG_VERSION 3u
#define AOS_LOG_PAGE 4096u
#define AOS_LOG_DATA 4080u
#define AOS_LOG_CLIENTS 64u
#define AOS_LOG_CONFIG_VA UINT64_C(0x1000a000)
#define AOS_LOG_CLIENT_VA UINT64_C(0x1000b000)
#define AOS_LOG_SERVER_VA UINT64_C(0x2b000000)
#define AOS_LOG_NOTIFY_CAP 31u
#define AOS_LOG_WAKE (UINT64_C(1) << 63)
#define AOS_LOG_DISABLED 0u
#define AOS_LOG_CLIENT 1u
#define AOS_LOG_SERVER 2u
typedef struct {
    /* The mapped slot identifies the writer. Word 1 reports incomplete
     * appends modulo 2^32. Like the payload this is untrusted telemetry. */
    uint32_t magic, lost_writes, head, tail;
    uint8_t data[AOS_LOG_DATA];
} aos_log_ring_t;
typedef struct { uint32_t enabled, service_id; char name[32]; } aos_log_identity_t;
typedef struct {
    uint32_t magic, version, role, slot, count, reserved[3];
    aos_log_identity_t clients[AOS_LOG_CLIENTS];
} aos_log_config_t;
_Static_assert(sizeof(aos_log_ring_t) == AOS_LOG_PAGE, "one log ring per page");
_Static_assert(sizeof(aos_log_config_t) <= AOS_LOG_PAGE, "log config fits page");

/* SPSC fast path for fixed-size records without embedded NULs. The caller
 * supplies exactly len readable bytes, disjoint from the ring. Preserve
 * the string writer's prefix retention, release order and loss counter. */
static inline uint32_t aos_log_ring_append(aos_log_ring_t *ring, const char *record, uint32_t len)
{
    if (!ring || !record || ring->magic != AOS_LOG_MAGIC) return 0;
    uint32_t head = __atomic_load_n(&ring->head, __ATOMIC_RELAXED);
    uint32_t tail = __atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE);
    if (head >= AOS_LOG_DATA || tail >= AOS_LOG_DATA) {
        __atomic_fetch_add(&ring->lost_writes, 1u, __ATOMIC_RELEASE);
        return 0;
    }
    uint32_t space = (tail > head ? tail : tail + AOS_LOG_DATA) - head - 1u;
    uint32_t n = len < space ? len : space;
    if (n == len && len <= AOS_LOG_DATA - head) {
        uint8_t *dst = ring->data + head;
        /* Keep short fixed records inline on strict-alignment Arm, even
         * at odd ring positions. Volatile byte stores prevent folding the
         * loop back into a library call. The release below publishes it. */
        if (__builtin_constant_p(len) && len <= 32u) {
            volatile uint8_t *to = dst;
            for (uint32_t i = 0; i < len; ++i) to[i] = (uint8_t)record[i];
        } else {
            __builtin_memcpy(dst, record, len);
        }
        head += len;
        if (head == AOS_LOG_DATA) head = 0;
    } else {
        for (uint32_t i = 0; i < n; i++) {
            ring->data[head++] = (uint8_t)record[i];
            if (head == AOS_LOG_DATA) head = 0;
        }
    }
    __atomic_store_n(&ring->head, head, __ATOMIC_RELEASE);
    if (n != len) __atomic_fetch_add(&ring->lost_writes, 1u, __ATOMIC_RELEASE);
    return n;
}

/* Single producer, single consumer. Best effort: retain queued bytes, drop
 * new bytes beyond available space. Snapshot and bound untrusted cursors.
 * No caller-selected slot, allocation, IPC call or unbounded string scan. */
static inline uint32_t aos_log_ring_write(aos_log_ring_t *ring, const char *text)
{
    if (!ring || !text || ring->magic != AOS_LOG_MAGIC) return 0;
    uint32_t head = __atomic_load_n(&ring->head, __ATOMIC_RELAXED);
    uint32_t tail = __atomic_load_n(&ring->tail, __ATOMIC_ACQUIRE);
    if (head >= AOS_LOG_DATA || tail >= AOS_LOG_DATA) {
        __atomic_fetch_add(&ring->lost_writes, 1u, __ATOMIC_RELEASE);
        return 0;
    }
    /* Leave one byte unused. The acquired tail bounds both spans even
     * when the consumer advances while this record is being copied. */
    uint32_t space = (tail > head ? tail : tail + AOS_LOG_DATA) - head - 1;
    uint32_t first = AOS_LOG_DATA - head;
    if (first > space) first = space;
    uint32_t n = 0;
    for (; n < first && text[n]; ++n) ring->data[head + n] = (uint8_t)text[n];
    head += n;
    if (head == AOS_LOG_DATA) {
        head = 0;
        for (; n < space && text[n]; ++n) ring->data[head++] = (uint8_t)text[n];
    }
    /* Publish a retained prefix before its loss notice. A collector that
     * acquires the notice must see at least this update to head. */
    __atomic_store_n(&ring->head, head, __ATOMIC_RELEASE);
    if (text[n]) __atomic_fetch_add(&ring->lost_writes, 1u, __ATOMIC_RELEASE);
    return n;
}
#endif
