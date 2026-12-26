/*
 * Serial Device PD IPC Contract
 *
 * The serial_pd owns the UART hardware exclusively via a seL4 device frame
 * capability.  Callers open a port, perform I/O, and close it.
 *
 * Channel: CH_SERIAL_PD (see agentos.h)
 * Opcodes: MSG_SERIAL_* (see agentos.h)
 *
 * Invariants:
 *   - MSG_SERIAL_OPEN returns a client_slot; all subsequent calls use it.
 *   - The PL011 mux permits multiple clients of the same UART. A slot
 *     belongs to the endpoint badge that opened it until close. Foreign
 *     and closed slots both return SERIAL_ERR_BAD_SLOT. Per-caller transfer
 *     pages are restricted to trusted clients. READ and CONFIGURE also
 *     require separate grants. Port zero does not imply permission.
 *   - PL011 requests use the full sel4_msg_t frame and exactly the data
 *     length of the corresponding request struct. The label equals MR0
 *     (opcode). MR0 and MR1 (byte count) are zero-extended 32-bit values.
 *     Unused request bytes are ignored. Malformed headers cannot mutate
 *     slots and produce BAD_ARG with an empty, zero-filled response.
 *   - PL011 replies carry eight words. The label matches MR0 and MR1
 *     counts payload bytes (0, 4, 8 or 20). Bytes beyond MR1 are zero,
 *     including the unused half of a partially occupied word.
 *   - MSG_SERIAL_WRITE data must be placed in serial_shmem before the call.
 *     Only the configured collector may exceed 256 bytes per call.
 *   - MSG_SERIAL_READ returns available byte count; data placed in serial_shmem.
 *   - MSG_SERIAL_CONFIGURE is valid only on an open client_slot.
 *   - dbg_puts() is only used before serial_pd is initialized (early boot).
 *     After MSG_SERIAL_STATUS reports port as ready, all output goes via IPC.
 */

#pragma once
#include "../agentos.h"

/* ─── Channel IDs ────────────────────────────────────────────────────────── */
#define SERIAL_PD_CH_CONTROLLER  CH_SERIAL_PD

/* ─── Configuration ──────────────────────────────────────────────────────── */
#include "serial_limits.h"
#define SERIAL_MAX_CLIENTS      8u

/*
 * Each PL011 caller has its own transfer page mapped at the same VA.
 * The driver selects it by the opening badge. Within a page a slot
 * selects the transfer offset. All ports share a two-slot limit per
 * badge. Root retains room for two opens and the collector for one.
 * Writes are bounded by the caller limit in serial_limits.h and reads by the stride.
 */
#define SERIAL_SHMEM_SLOT_STRIDE 512u
_Static_assert(SERIAL_COLLECTOR_WRITE_BYTES <= SERIAL_SHMEM_SLOT_STRIDE,
               "collector write must fit one slot");
#define SERIAL_SHMEM_SLOT_OFFSET(slot) ((uint32_t)(slot) * SERIAL_SHMEM_SLOT_STRIDE)
/* PL011 only. The client VA and slot offsets stay fixed. Driver page
 * zero is for the unbadged root endpoint. PD i uses driver page i+1.
 * Root supplies the immutable policy in a separate read-only page. */
#define SERIAL_TRANSFER_PAGE 4096u
#define SERIAL_TRANSFER_CLIENTS 64u
#define SERIAL_SLOTS_PER_OWNER 2u
/* One bit per PD index. Root diagnostic calls have neither privilege. */
typedef struct serial_transfer_policy {
    uint64_t clients;
    uint64_t receive;
    uint64_t configure;
    uint64_t collector_badge; /* Zero if absent. Grants no receive or configuration rights. */
} serial_transfer_policy_t;
#define SERIAL_TRANSFER_CONFIG_VA 0x2b100000UL
#define SERIAL_TRANSFER_SERVER_VA (SERIAL_TRANSFER_CONFIG_VA + SERIAL_TRANSFER_PAGE)
#define SERIAL_TRANSFER_BADGE(i) ((UINT64_C(2) << 48) | ((uint64_t)(i) << 32))
_Static_assert(SERIAL_SHMEM_SLOT_STRIDE * SERIAL_MAX_CLIENTS == SERIAL_TRANSFER_PAGE,
               "one page per serial caller");

/* ─── Request structs ────────────────────────────────────────────────────── */

struct serial_req_open {
    uint32_t port_id;           /* PL011: 0 raw, else caller-selected [portN] in decimal */
};

struct serial_req_close {
    uint32_t client_slot;
};

struct serial_req_write {
    uint32_t client_slot;
    uint32_t len;               /* bytes in serial_shmem (capped by caller limit) */
};

struct serial_req_read {
    uint32_t client_slot;
    uint32_t max;               /* max bytes to place in serial_shmem */
};

struct serial_req_status {
    uint32_t client_slot;
};

struct serial_req_configure {
    uint32_t client_slot;
    uint32_t baud;              /* port 0 sets shared rate, virtual ports must match it */
    uint32_t flags;             /* SERIAL_FLAG_* */
};

#define SERIAL_FLAG_PARITY_NONE  0x00u
#define SERIAL_FLAG_PARITY_EVEN  0x01u
#define SERIAL_FLAG_PARITY_ODD   0x02u
#define SERIAL_FLAG_STOP_1       0x00u
#define SERIAL_FLAG_STOP_2       0x10u
#define SERIAL_FLAG_FLOW_NONE    0x00u
#define SERIAL_FLAG_FLOW_RTS_CTS 0x20u

/* ─── Reply structs ──────────────────────────────────────────────────────── */

struct serial_reply_open {
    uint32_t ok;
    uint32_t client_slot;
};

struct serial_reply_close {
    uint32_t ok;
};

/* PL011 reports bytes accepted by the FIFO, excluding the port banner.
 * Even on SEL4_ERR_BUSY, written may be nonzero. Never retry that prefix. */
struct serial_reply_write {
    uint32_t ok;
    uint32_t written;
};

struct serial_reply_read {
    uint32_t ok;
    uint32_t count;             /* bytes placed in serial_shmem */
};

struct serial_reply_status {
    uint32_t ok;
    uint32_t baud;              /* shared line rate, counters below are slot-local */
    uint32_t rx_count;          /* arrivals including software drops, modulo 2^32 */
    uint32_t tx_count;          /* bytes transmitted since open */
    uint32_t error_flags;       /* SERIAL_ERR_* bitmask */
};

#define SERIAL_ERR_OVERRUN  (1u << 0)
#define SERIAL_ERR_FRAMING  (1u << 1)
#define SERIAL_ERR_PARITY   (1u << 2)
#define SERIAL_ERR_TX_STALLED (1u << 3) /* Sticky until close. */
#define SERIAL_ERR_RX_DROPPED (1u << 4) /* Slot full, oldest bytes retained until read. Sticky until close. */
#define SERIAL_RX_CAPACITY 511u

struct serial_reply_configure {
    uint32_t ok;
};

/* ─── Error codes ────────────────────────────────────────────────────────── */

enum serial_error {
    SERIAL_OK               = 0,
    SERIAL_ERR_NO_SLOTS     = 1,  /* Table full or remaining slots reserved */
    SERIAL_ERR_BAD_PORT     = 2,
    SERIAL_ERR_BAD_SLOT     = 3,
    SERIAL_ERR_BAD_BAUD     = 4,
    SERIAL_ERR_NOT_OPEN     = 5,
    SERIAL_ERR_UNAVAILABLE  = 6,  /* SEL4_ERR_BUSY, preserve accepted prefix */
    SERIAL_ERR_DENIED       = 7,  /* SEL4_ERR_FORBIDDEN, no hardware access */
    SERIAL_ERR_QUOTA        = 8,  /* SEL4_ERR_NO_MEM, caller already holds two slots */
};
