/*
 * serial_pd.c — agentOS Serial I/O Protection Domain  [E5-S7: raw seL4 IPC]
 *
 * Owns the UART hardware exclusively.  No other PD may map the UART
 * device frame.  Guest VMMs and all other PDs reach serial I/O via IPC.
 *
 * Physical layer: ARM PL011 UART (AArch64 boards).
 * Virtual ports: up to SERIAL_MAX_CLIENTS, multiplexed on one physical UART.
 *   - port_id 0 : raw (no banner)
 *   - port_id N : output prefixed with "[portN] "
 *
 * IPC protocol (sel4_server_t dispatch, opcode in req->opcode):
 *   MSG_SERIAL_OPEN      data[0..3]=port_id  → rep: data[0..3]=ok  data[4..7]=slot
 *   MSG_SERIAL_CLOSE     data[0..3]=slot     → rep: data[0..3]=ok
 *   MSG_SERIAL_WRITE     data[0..3]=slot data[4..7]=len; TX data in shmem → data[0..3]=written
 *   MSG_SERIAL_READ      data[0..3]=slot data[4..7]=max → data[0..3]=count; RX data in shmem
 *   MSG_SERIAL_STATUS    data[0..3]=slot → ok, shared baud, rx, tx, errors
 *   MSG_SERIAL_CONFIGURE data[0..3]=slot data[4..7]=baud data[8..11]=flags → data[0..3]=ok
 *
 * Entry point:
 *   void serial_pd_main(seL4_CPtr my_ep, seL4_CPtr ns_ep)
 *
 * Priority: 180  (above workers/agents; below eventbus)
 * Mode: passive  (woken by IPC from callers)
 *
 * AGENTS.md Rule 6: This is the generic serial PD.  No guest OS or other PD
 * implements its own UART driver.
 *
 * Bugs fixed in this migration (E5-S7):
 *   - OP_SERIAL_OPEN reply: now correctly returns MR0=ok, MR1=slot_id via
 *     sel4_server_t rep->data layout (was relying on microkit_mr_set which
 *     placed results in the wrong layout for the raw seL4 reply path).
 *   - microkit_dbg_puts replaced with seL4_DebugPutChar loop.
 *   - Channel-based dispatch removed; nameserver registration added.
 *
 * Copyright (c) 2026 The agentOS Project
 * SPDX-License-Identifier: BSD-2-Clause
 */

/* ── Conditional compilation ─────────────────────────────────────────────── */

#ifdef AGENTOS_TEST_HOST
/*
 * Host-side test build: provide minimal type stubs so this file compiles
 * without seL4 or Microkit headers.  The test file provides framework.h
 * (which defines microkit_mr_set/get) before including this unit.
 */
#include <stdint.h>
#include <stdbool.h>
#include <string.h>

typedef unsigned long      seL4_CPtr;
#include "sel4_msg_types.h"

typedef uint32_t (*sel4_handler_fn)(sel4_badge_t badge,
                                     const sel4_msg_t *req,
                                     sel4_msg_t *rep,
                                     void *ctx);
#define SEL4_SERVER_MAX_HANDLERS 32u
typedef struct {
    struct {
        uint32_t        opcode;
        sel4_handler_fn fn;
        void           *ctx;
    } handlers[SEL4_SERVER_MAX_HANDLERS];
    uint32_t  handler_count;
    seL4_CPtr ep;
} sel4_server_t;

static inline void sel4_server_init(sel4_server_t *srv, seL4_CPtr ep)
{
    srv->handler_count = 0;
    srv->ep            = ep;
    for (uint32_t i = 0; i < SEL4_SERVER_MAX_HANDLERS; i++) {
        srv->handlers[i].opcode = 0;
        srv->handlers[i].fn     = (sel4_handler_fn)0;
        srv->handlers[i].ctx    = (void *)0;
    }
}
static inline int sel4_server_register(sel4_server_t *srv, uint32_t opcode,
                                        sel4_handler_fn fn, void *ctx)
{
    if (srv->handler_count >= SEL4_SERVER_MAX_HANDLERS) return -1;
    srv->handlers[srv->handler_count].opcode = opcode;
    srv->handlers[srv->handler_count].fn     = fn;
    srv->handlers[srv->handler_count].ctx    = ctx;
    srv->handler_count++;
    return 0;
}
static inline uint32_t sel4_server_dispatch(sel4_server_t *srv,
                                             sel4_badge_t badge,
                                             const sel4_msg_t *req,
                                             sel4_msg_t *rep)
{
    for (uint32_t i = 0; i < srv->handler_count; i++) {
        if (srv->handlers[i].opcode == req->opcode) {
            uint32_t rc = srv->handlers[i].fn(badge, req, rep,
                                               srv->handlers[i].ctx);
            rep->opcode = rc;
            return rc;
        }
    }
    rep->opcode = SEL4_ERR_INVALID_OP;
    rep->length = 0;
    return SEL4_ERR_INVALID_OP;
}
static inline void sel4_call(seL4_CPtr ep, const sel4_msg_t *req, sel4_msg_t *rep)
{
    (void)ep; (void)req;
    rep->opcode = 0;
    rep->length = 0;
}
static inline void seL4_DebugPutChar(char c) { (void)c; }

#else /* !AGENTOS_TEST_HOST — production build */

#include <stdint.h>
#include <stdbool.h>
#include "sel4_server.h"    /* sel4_server_t, sel4_server_init/register/run */
#include "sel4_client.h"    /* sel4_client_t, sel4_client_call */
#include "sel4_ipc.h"       /* sel4_msg_t, sel4_badge_t, SEL4_ERR_* */
#include "system_desc.h"    /* PD_IRQHANDLER_SLOT_BASE */
#include <sel4/sel4.h>      /* seL4_DebugPutChar */

#endif /* AGENTOS_TEST_HOST */

/* ── Contract opcodes ────────────────────────────────────────────────────── */

#include "contracts/serial_contract.h"

/* Nameserver opcode */
#ifndef OP_NS_REGISTER
#define OP_NS_REGISTER 0xD0u
#endif
#ifndef NS_OK
#define NS_OK 0u
#endif
#ifndef NS_NAME_MAX
#define NS_NAME_MAX 32
#endif

/* ── PL011 UART register offsets ────────────────────────────────────────── */

#define UART_DR     0x000u
#define UART_RSR    0x004u
#define UART_FR     0x018u
#define UART_IBRD   0x024u
#define UART_FBRD   0x028u
#define UART_LCR_H  0x02Cu
#define UART_CR     0x030u
#define UART_IMSC   0x038u
#define UART_MIS    0x040u

#define UART_FR_TXFF  (1u << 5)
#define UART_FR_RXFE  (1u << 4)
#define UART_FR_BUSY  (1u << 3)

#define UART_CR_RXE    (1u << 9)
#define UART_CR_TXE    (1u << 8)
#define UART_CR_UARTEN (1u << 0)

#define UART_LCR_FEN   (1u << 4)
#define UART_LCR_WLEN8 (3u << 5)

#define UART_DR_OE  (1u << 11)
#define UART_DR_FE  (1u << 8)
#define UART_DR_PE  (1u << 9)

/* ── Per-slot RX ring buffer ─────────────────────────────────────────────── */

#define RX_BUF_SIZE  (SERIAL_RX_CAPACITY + 1u)
#define PL011_RX_BUDGET 64u
_Static_assert(SERIAL_RX_CAPACITY <= SERIAL_SHMEM_SLOT_STRIDE, "RX prefix fits slot");

typedef struct {
    uint8_t  data[RX_BUF_SIZE];
    uint32_t head;
    uint32_t tail;
} rx_ring_t;

/* ── Virtual client slot ─────────────────────────────────────────────────── */

typedef struct {
    bool      open;
    sel4_badge_t owner;
    bool      receive, configure;
    uint32_t  port_id;
    uint32_t  flags;
    uint32_t  rx_count;
    uint32_t  tx_count;
    uint32_t  err_flags;
    rx_ring_t rx;
} serial_client_t;

/* ── Module state ────────────────────────────────────────────────────────── */

/*
 * uart_mmio_vaddr — UART MMIO virtual address.
 * In production the root task maps PL011 at this fixed driver VA before
 * starting the PD.  In tests the harness supplies a stub buffer (or leaves 0).
 */
#ifdef AGENTOS_TEST_HOST
uintptr_t uart_mmio_vaddr;
#else
uintptr_t uart_mmio_vaddr = 0x10001000UL;
#endif

#ifdef AGENTOS_TEST_HOST
uintptr_t serial_shmem_vaddr;
static serial_transfer_policy_t test_policy;
#define SERIAL_POLICY test_policy
#else
static const uintptr_t serial_shmem_vaddr = SERIAL_TRANSFER_SERVER_VA;
#define SERIAL_POLICY (*(const volatile serial_transfer_policy_t *)SERIAL_TRANSFER_CONFIG_VA)
#endif

/* A request supplies no frame index. Reject malformed and unassigned
 * endpoint badges before an OPEN can allocate a slot. Other operations
 * require that same owner. Badge zero selects the root diagnostic page. */
static bool transfer_index(sel4_badge_t badge, uint32_t *page)
{
    if (!badge) {
        *page = 0;
        return true;
    }
    uint32_t index = (uint32_t)(badge >> 32) & 0xffffu;
    if (index >= SERIAL_TRANSFER_CLIENTS || badge != SERIAL_TRANSFER_BADGE(index) ||
        !(SERIAL_POLICY.clients & (UINT64_C(1) << index))) return false;
    *page = index + 1u;
    return true;
}

static uint8_t *transfer_page(sel4_badge_t badge)
{
    uint32_t page;
    if (!serial_shmem_vaddr || !transfer_index(badge, &page)) return NULL;
    return (uint8_t *)(serial_shmem_vaddr + (uintptr_t)page * SERIAL_TRANSFER_PAGE);
}

static serial_client_t clients[SERIAL_MAX_CLIENTS];
static bool            hw_ready = false;
static uint32_t        line_baud = 115200;

/* Server instance */
static sel4_server_t g_srv;

/* ── Data-field helpers (little-endian uint32 in sel4_msg_t.data) ─────────── */

static inline uint32_t data_rd32(const uint8_t *d, int off)
{
    return (uint32_t)d[off    ]
         | ((uint32_t)d[off+1] <<  8)
         | ((uint32_t)d[off+2] << 16)
         | ((uint32_t)d[off+3] << 24);
}

/* Serialize only declared fields. A stale byte in the local reply must
 * never cross into another client's IPC buffer, even on an error. */
static inline uint32_t serial_encode_reply(const sel4_msg_t *rep, volatile uint64_t mr[8])
{
    _Static_assert(sizeof(struct serial_reply_status) == 20 &&
                   sizeof(struct serial_reply_open) == 8 &&
                   sizeof(struct serial_reply_read) == 8 &&
                   sizeof(struct serial_reply_write) == 8 &&
                   sizeof(struct serial_reply_close) == 4 &&
                   sizeof(struct serial_reply_configure) == 4, "PL011 reply layout");
    uint32_t label = rep->opcode, length = rep->length;
    uint64_t first = 0, counts = 0, flags = 0;
    switch (length) {
    case 20:
        counts = data_rd32(rep->data, 8) | ((uint64_t)data_rd32(rep->data, 12) << 32);
        flags = data_rd32(rep->data, 16);
        /* fall through */
    case 8:
        first = (uint64_t)data_rd32(rep->data, 4) << 32;
        /* fall through */
    case 4:
        first |= data_rd32(rep->data, 0);
        break;
    case 0:
        break;
    default:
        label = SEL4_ERR_INTERNAL;
        length = 0;
    }
    mr[0] = label;
    mr[1] = length;
    mr[2] = first;
    mr[3] = counts;
    mr[4] = flags;
    mr[5] = 0;
    mr[6] = 0;
    mr[7] = 0;
    return label;
}

static inline void data_wr32(uint8_t *d, int off, uint32_t v)
{
    d[off  ] = (uint8_t)(v      );
    d[off+1] = (uint8_t)(v >>  8);
    d[off+2] = (uint8_t)(v >> 16);
    d[off+3] = (uint8_t)(v >> 24);
}

/* ── Debug output ────────────────────────────────────────────────────────── */

static void dbg_puts(const char *s)
{
#ifdef CONFIG_PRINTING
    for (; *s; s++)
        seL4_DebugPutChar(*s);
#else
    (void)s;
#endif
}

/* ── MMIO helpers ────────────────────────────────────────────────────────── */

static inline volatile uint32_t *uart_reg(uint32_t off)
{
    return (volatile uint32_t *)(uart_mmio_vaddr + off);
}

static inline uint32_t pl011_rd(uint32_t off)   { return *uart_reg(off); }
static inline void     pl011_wr(uint32_t off, uint32_t v) { *uart_reg(off) = v; }

/* ── PL011 driver ────────────────────────────────────────────────────────── */

/*
 * Baud divisors for a 24 MHz UARTCLK (QEMU virt / RPI3 default).
 * Formula: IBRD = floor(UARTCLK / (16 * baud))
 *          FBRD = round((UARTCLK / (16 * baud) - IBRD) * 64)
 */
/* Bound work conditional on each MMIO access returning. This is a
 * per-operation count of blocked samples, not a wall clock guarantee. */
#define PL011_WAIT_LIMIT 65536u
#ifdef AGENTOS_LOG_RING_TEST
static bool force_full;
static uint8_t corrupt_receipt;
#endif
static inline uint32_t pl011_flags(void)
{
#ifdef AGENTOS_LOG_RING_TEST
    if (force_full) return UART_FR_TXFF;
#endif
    return pl011_rd(UART_FR);
}

static bool pl011_wait_clear(uint32_t mask, uint32_t *remaining)
{
    while (pl011_flags() & mask) {
        if (--*remaining == 0) return false;
    }
    return true;
}

static bool pl011_set_baud(uint32_t baud, bool initial)
{
    uint32_t ibrd, fbrd;

    switch (baud) {
    case 9600:   ibrd = 156; fbrd = 16; break;
    case 38400:  ibrd = 39;  fbrd = 4;  break;
    case 57600:  ibrd = 26;  fbrd = 3;  break;
    default: return false;
    case 115200: ibrd = 13;  fbrd = 1;  break;
    }

    /* Must be done while UART is disabled */
    uint32_t cr = pl011_rd(UART_CR);
    pl011_wr(UART_CR, 0);
    uint32_t remaining = PL011_WAIT_LIMIT;
    if (!pl011_wait_clear(UART_FR_BUSY, &remaining)) {
        pl011_wr(UART_CR, cr);
        return false;
    }

    pl011_wr(UART_IBRD,  ibrd);
    pl011_wr(UART_FBRD,  fbrd);
    pl011_wr(UART_LCR_H, UART_LCR_WLEN8 | UART_LCR_FEN);
    if (initial) pl011_wr(UART_IMSC, 1u << 4);
    pl011_wr(UART_CR, (initial ? 0u : cr) | UART_CR_UARTEN | UART_CR_TXE | UART_CR_RXE);
    line_baud = baud;
    return true;
}

static bool pl011_init(void)
{
    return pl011_set_baud(115200, true);
}

static bool pl011_putc(char c, uint32_t *remaining)
{
#if defined(AGENTOS_TEST_HOST) && defined(SERIAL_PD_TEST_PUTC)
    if (!pl011_wait_clear(UART_FR_TXFF, remaining)) return false;
    extern void SERIAL_PD_TEST_PUTC(char c);
    SERIAL_PD_TEST_PUTC(c);
#else
    if (!pl011_wait_clear(UART_FR_TXFF, remaining)) return false;
    pl011_wr(UART_DR, (uint32_t)(uint8_t)c);
#endif
    return true;
}

static bool pl011_puts(const char *s, uint32_t *remaining)
{
    for (; *s; s++) if (!pl011_putc(*s, remaining)) return false;
    return true;
}

static bool pl011_put_banner(uint32_t port_id, uint32_t *remaining)
{
    if (port_id == 0) return true;

    /* Ten decimal digits suffice for every uint32_t. Keep one polling
     * budget across the entire prefix and payload. */
    char suffix[13] = {[10] = ']', [11] = ' '};
    unsigned start = 10;
    do {
        suffix[--start] = (char)('0' + port_id % 10);
        port_id /= 10;
    } while (port_id);
    return pl011_puts("[port", remaining) && pl011_puts(suffix + start, remaining);
}

/* ── RX ring helpers ─────────────────────────────────────────────────────── */

static bool rx_push(rx_ring_t *r, uint8_t c)
{
    uint32_t next = (r->head + 1) % RX_BUF_SIZE;
    if (next == r->tail) return false;
    r->data[r->head] = c;
    r->head = next;
    return true;
}

static uint32_t rx_drain(rx_ring_t *r, uint8_t *dst, uint32_t max)
{
    uint32_t n = 0;
    while (n < max && r->tail != r->head) {
        dst[n++] = r->data[r->tail];
        r->tail  = (r->tail + 1) % RX_BUF_SIZE;
    }
    return n;
}

/* ── Hardware RX poll ────────────────────────────────────────────────────── */

static void deliver_rx(uint8_t c, uint32_t err)
{
    for (uint32_t i = 0; i < SERIAL_MAX_CLIENTS; i++) {
        if (!clients[i].open || !clients[i].receive || clients[i].port_id != 0) continue;
        if (!rx_push(&clients[i].rx, c)) clients[i].err_flags |= SERIAL_ERR_RX_DROPPED;
        clients[i].rx_count++;
        clients[i].err_flags |= err;
    }
}

static void poll_hw_rx(void)
{
    if (!hw_ready) return;

    /* Only RX is enabled. FIFO reads deassert its level when drained.
     * Clearing ICR here could mask queued data or a concurrent arrival
     * before the IRQ handler is rearmed. Bound both READ and IRQ work. */
    for (uint32_t i = 0; i < PL011_RX_BUDGET; ++i) {
        if (pl011_rd(UART_FR) & UART_FR_RXFE) break;
        uint32_t dr  = pl011_rd(UART_DR);
        uint8_t  c   = (uint8_t)(dr & 0xFF);
        uint32_t err = 0;

        if (dr & UART_DR_OE) err |= SERIAL_ERR_OVERRUN;
        if (dr & UART_DR_FE) err |= SERIAL_ERR_FRAMING;
        if (dr & UART_DR_PE) err |= SERIAL_ERR_PARITY;

        deliver_rx(c, err);
    }
}

/* ── IPC handlers ────────────────────────────────────────────────────────── */

/*
 * handle_open — MSG_SERIAL_OPEN
 *
 * Request data layout:
 *   data[0..3] = port_id
 *
 * Reply data layout (fix for pre-existing bug: was using microkit_mr_set
 * which did not map to the correct raw IPC reply fields):
 *   data[0..3] = SERIAL_OK (0) or error code
 *   data[4..7] = slot_id (only valid when data[0..3] == SERIAL_OK)
 */
static uint32_t handle_open(sel4_badge_t badge, const sel4_msg_t *req,
                              sel4_msg_t *rep, void *ctx)
{
    (void)ctx;
    uint32_t page;
    if (!transfer_index(badge, &page)) return SEL4_ERR_BAD_ARG;
    uint64_t bit = page ? UINT64_C(1) << (page - 1u) : 0;

    uint32_t port_id = data_rd32(req->data, 0);

    /* Account from the live table so close and reuse cannot leave stale
     * charges. Reserve capacity, not fixed indices: existing callers
     * still get the first free slot. Root may need two diagnostic logs. */
    const sel4_badge_t collector = SERIAL_POLICY.collector_badge;
    uint32_t owned = 0, free_slots = 0, root_open = 0, slot = SERIAL_MAX_CLIENTS;
    bool collector_open = false;
    for (uint32_t i = 0; i < SERIAL_MAX_CLIENTS; i++) {
        if (!clients[i].open) {
            if (!free_slots) slot = i;
            ++free_slots;
            continue;
        }
        if (clients[i].owner == badge) ++owned;
        if (!clients[i].owner) ++root_open;
        if (collector && clients[i].owner == collector) collector_open = true;
    }
    uint32_t reserved = badge ? SERIAL_SLOTS_PER_OWNER - root_open : 0;
    if (collector && badge != collector && !collector_open) ++reserved;
    if (owned >= SERIAL_SLOTS_PER_OWNER || free_slots <= reserved) {
        data_wr32(rep->data, 0, owned >= SERIAL_SLOTS_PER_OWNER ?
                  SERIAL_ERR_QUOTA : SERIAL_ERR_NO_SLOTS);
        rep->length = sizeof(struct serial_reply_open);
        return SEL4_ERR_NO_MEM;
    }

    clients[slot] = (serial_client_t){
        .open = true, .owner = badge, .port_id = port_id,
        .receive = (SERIAL_POLICY.receive & bit) != 0,
        .configure = (SERIAL_POLICY.configure & bit) != 0,
    };
    data_wr32(rep->data, 0, SERIAL_OK);
    data_wr32(rep->data, 4, slot);
    rep->length = sizeof(struct serial_reply_open);
    return SEL4_ERR_OK;
}

/*
 * handle_close — MSG_SERIAL_CLOSE
 *
 * Request data layout:
 *   data[0..3] = slot
 *
 * Reply data layout:
 *   data[0..3] = SERIAL_OK or error code
 */
static uint32_t handle_close(sel4_badge_t badge, const sel4_msg_t *req,
                               sel4_msg_t *rep, void *ctx)
{
    (void)badge; (void)ctx;

    uint32_t slot = data_rd32(req->data, 0);

    if (slot >= SERIAL_MAX_CLIENTS || !clients[slot].open) {
        data_wr32(rep->data, 0, SERIAL_ERR_BAD_SLOT);
        rep->length = 4;
        return SEL4_ERR_BAD_ARG;
    }

    clients[slot].open = false;
    data_wr32(rep->data, 0, SERIAL_OK);
    rep->length = 4;
    return SEL4_ERR_OK;
}

/*
 * handle_write — MSG_SERIAL_WRITE
 *
 * Request data layout:
 *   data[0..3] = slot
 *   data[4..7] = len (bytes in serial_shmem)
 *
 * Reply data layout:
 *   data[0..3] = SERIAL_OK or error code
 *   data[4..7] = bytes written
 */
/* Called only by serial_write after validating the badge and slot. */
static uint32_t handle_write(sel4_badge_t badge, uint32_t slot, uint32_t len,
                             sel4_msg_t *rep)
{
    const uint32_t limit = badge && badge == SERIAL_POLICY.collector_badge
        ? SERIAL_COLLECTOR_WRITE_BYTES : SERIAL_MAX_WRITE_BYTES;
    if (len > limit) len = limit;

    uint32_t remaining = PL011_WAIT_LIMIT, written = 0;
    const uint8_t *page = transfer_page(badge);
    bool ok = hw_ready && page &&
              pl011_put_banner(clients[slot].port_id, &remaining);
    if (ok) {
        const uint8_t *data = page +
                              SERIAL_SHMEM_SLOT_OFFSET(slot);
        while (written < len) {
#ifdef AGENTOS_LOG_RING_TEST
            /* Only the isolated log test image recognizes this payload. */
            force_full = written == 2 && len == 3 &&
                data[0] == 'T' && data[1] == 'X' && data[2] == '!';
#endif
            if (!pl011_putc((char)data[written], &remaining)) {
                ok = false;
                break;
            }
            written++;
        }
#ifdef AGENTOS_LOG_RING_TEST
        force_full = false;
        /* Test image only. Damage the receipt after genuine UART output. */
        if (ok && badge == SERIAL_POLICY.collector_badge && len == 4 &&
            data[0] == 'A' && data[1] == 'C' && data[2] == 'K' &&
            data[3] >= '1' && data[3] <= '5')
            corrupt_receipt = data[3] - '0';
#endif
    }

    clients[slot].tx_count += written;
    if (!ok) clients[slot].err_flags |= SERIAL_ERR_TX_STALLED;
    data_wr32(rep->data, 0, ok ? SERIAL_OK : SERIAL_ERR_UNAVAILABLE);
    data_wr32(rep->data, 4, written);
    rep->length = 8;
    return ok ? SEL4_ERR_OK : SEL4_ERR_BUSY;
}

/*
 * handle_read — MSG_SERIAL_READ
 *
 * Request data layout:
 *   data[0..3] = slot
 *   data[4..7] = max bytes to read
 *
 * Reply data layout:
 *   data[0..3] = SERIAL_OK or error code
 *   data[4..7] = count (bytes placed in serial_shmem)
 */
static uint32_t handle_read(sel4_badge_t badge, const sel4_msg_t *req,
                              sel4_msg_t *rep, void *ctx)
{
    (void)badge; (void)ctx;

    uint32_t slot = data_rd32(req->data, 0);
    uint32_t max  = data_rd32(req->data, 4);

    if (slot >= SERIAL_MAX_CLIENTS || !clients[slot].open) {
        data_wr32(rep->data, 0, SERIAL_ERR_BAD_SLOT);
        data_wr32(rep->data, 4, 0u);
        rep->length = 8;
        return SEL4_ERR_BAD_ARG;
    }
    if (!clients[slot].receive) {
        data_wr32(rep->data, 0, SERIAL_ERR_DENIED);
        rep->length = 4;
        return SEL4_ERR_FORBIDDEN;
    }

    poll_hw_rx();

    if (max > RX_BUF_SIZE) max = RX_BUF_SIZE;
    if (max > SERIAL_SHMEM_SLOT_STRIDE) max = SERIAL_SHMEM_SLOT_STRIDE;

    uint8_t *shmem = transfer_page(badge);
    uint32_t n     = 0;
    if (shmem) {
        n = rx_drain(&clients[slot].rx, shmem + SERIAL_SHMEM_SLOT_OFFSET(slot),
                     max);
    }

    data_wr32(rep->data, 0, SERIAL_OK);
    data_wr32(rep->data, 4, n);
    rep->length = 8;
    return SEL4_ERR_OK;
}

/*
 * handle_status — MSG_SERIAL_STATUS
 *
 * Request data layout:
 *   data[0..3] = slot
 *
 * Reply data layout:
 *   data[0..3]  = SERIAL_OK or error
 *   data[4..7]  = baud
 *   data[8..11] = rx_count
 *   data[12..15] = tx_count
 *   data[16..19] = err_flags
 */
static uint32_t handle_status(uint32_t slot, sel4_msg_t *rep)
{
    data_wr32(rep->data,  0, SERIAL_OK);
    data_wr32(rep->data,  4, line_baud);
    data_wr32(rep->data,  8, clients[slot].rx_count);
    data_wr32(rep->data, 12, clients[slot].tx_count);
    data_wr32(rep->data, 16, clients[slot].err_flags);
    rep->length = 20;
    return SEL4_ERR_OK;
}

/*
 * handle_configure — MSG_SERIAL_CONFIGURE
 *
 * Request data layout:
 *   data[0..3] = slot
 *   data[4..7] = baud
 *   data[8..11] = flags
 *
 * Reply data layout:
 *   data[0..3] = SERIAL_OK or error
 */
static uint32_t handle_configure(sel4_badge_t badge, const sel4_msg_t *req,
                                   sel4_msg_t *rep, void *ctx)
{
    (void)badge; (void)ctx;

    uint32_t slot  = data_rd32(req->data, 0);
    uint32_t baud  = data_rd32(req->data, 4);
    uint32_t flags = data_rd32(req->data, 8);

    if (slot >= SERIAL_MAX_CLIENTS || !clients[slot].open) {
        data_wr32(rep->data, 0, SERIAL_ERR_BAD_SLOT);
        rep->length = 4;
        return SEL4_ERR_BAD_ARG;
    }

    if (baud != 9600 && baud != 38400 && baud != 57600 && baud != 115200) {
        data_wr32(rep->data, 0, SERIAL_ERR_BAD_BAUD);
        rep->length = 4;
        return SEL4_ERR_BAD_ARG;
    }
    if (!clients[slot].configure) {
        data_wr32(rep->data, 0, SERIAL_ERR_DENIED);
        rep->length = 4;
        return SEL4_ERR_FORBIDDEN;
    }

    /* Reprogram hardware only for the "master" port (port_id == 0).
     * Virtual ports share the physical baud rate. */
    if (clients[slot].port_id != 0 && baud != line_baud) {
        data_wr32(rep->data, 0, SERIAL_ERR_BAD_BAUD);
        rep->length = 4;
        return SEL4_ERR_BAD_ARG;
    }
    if (clients[slot].port_id == 0 && (!hw_ready || !pl011_set_baud(baud, false))) {
        data_wr32(rep->data, 0, SERIAL_ERR_UNAVAILABLE);
        rep->length = 4;
        return SEL4_ERR_BUSY;
    }
    clients[slot].flags = flags;

    data_wr32(rep->data, 0, SERIAL_OK);
    rep->length = 4;
    return SEL4_ERR_OK;
}

/* ── Nameserver self-registration ────────────────────────────────────────── */

static void register_with_nameserver(seL4_CPtr ns_ep)
{
    if (!ns_ep) return;

    /*
     * OP_NS_REGISTER request data layout (matching nameserver.c handle_register):
     *   data[0..3]   = channel_id  (0 — serial_pd uses nameserver for discovery)
     *   data[4..7]   = pd_id       (serial_pd trace PD id)
     *   data[8..11]  = cap_classes (0 — serial is a device service)
     *   data[12..15] = version     (1)
     *   data[16..47] = name        (NS_NAME_MAX = 32 bytes, "serial")
     */
    sel4_msg_t req, rep;
    req.opcode = OP_NS_REGISTER;

    data_wr32(req.data,  0, 0u);    /* channel_id */
    data_wr32(req.data,  4, 16u);   /* pd_id = serial_pd */
    data_wr32(req.data,  8, 0u);    /* cap_classes */
    data_wr32(req.data, 12, 1u);    /* version */

    /* Copy service name "serial" into data[16..47] */
    const char *name = "serial";
    int i = 0;
    for (; name[i] && (16 + i) < 48; i++)
        req.data[16 + i] = (uint8_t)name[i];
    for (; (16 + i) < 48; i++)
        req.data[16 + i] = 0;

    req.length = 48;

    sel4_call(ns_ep, &req, &rep);
    /* Ignore return — if nameserver is offline, continue */
}

/* Compare the wire values before any narrowing by the generic IPC codec. */
static uint32_t serial_header(uint64_t label, uint64_t opcode, uint64_t bytes)
{
    if (label != opcode || opcode > UINT32_MAX || bytes > UINT32_MAX)
        return SEL4_ERR_BAD_ARG;
    switch (opcode) {
    case MSG_SERIAL_OPEN:
    case MSG_SERIAL_CLOSE:
    case MSG_SERIAL_STATUS:    return bytes == 4 ? SEL4_ERR_OK : SEL4_ERR_BAD_ARG;
    case MSG_SERIAL_READ:
    case MSG_SERIAL_WRITE:     return bytes == 8 ? SEL4_ERR_OK : SEL4_ERR_BAD_ARG;
    case MSG_SERIAL_CONFIGURE: return bytes == 12 ? SEL4_ERR_OK : SEL4_ERR_BAD_ARG;
    default: return SEL4_ERR_INVALID_OP;
    }
}

static inline bool serial_slot_owned(sel4_badge_t badge, uint32_t slot)
{
    return slot < SERIAL_MAX_CLIENTS && clients[slot].open && clients[slot].owner == badge;
}

static uint32_t serial_bad_slot(sel4_msg_t *rep)
{
    data_wr32(rep->data, 0, SERIAL_ERR_BAD_SLOT);
    rep->length = 4u;
    return SEL4_ERR_BAD_ARG;
}

static inline uint32_t serial_status(sel4_badge_t badge, uint32_t slot, sel4_msg_t *rep)
{
    if (!serial_slot_owned(badge, slot)) return serial_bad_slot(rep);
    return handle_status(slot, rep);
}

/* WRITE fits in MR2. Its high word is an untrusted byte count. */
static inline uint32_t serial_write(sel4_badge_t badge, uint64_t payload, sel4_msg_t *rep)
{
    uint32_t slot = (uint32_t)payload;
    if (!serial_slot_owned(badge, slot)) return serial_bad_slot(rep);
    return handle_write(badge, slot, (uint32_t)(payload >> 32), rep);
}

/* Call only after serial_header. The slot is an index, not authority. */
static uint32_t serial_dispatch(sel4_badge_t badge, const sel4_msg_t *req,
                                sel4_msg_t *rep)
{
    if (req->opcode != MSG_SERIAL_OPEN) {
        uint32_t slot = data_rd32(req->data, 0);
        if (req->opcode == MSG_SERIAL_STATUS) return serial_status(badge, slot, rep);
        if (req->opcode == MSG_SERIAL_WRITE)
            return serial_write(badge, slot | ((uint64_t)data_rd32(req->data, 4) << 32), rep);
        if (!serial_slot_owned(badge, slot)) return serial_bad_slot(rep);
    }
    return sel4_server_dispatch(&g_srv, badge, req, rep);
}

/* ── Test-host entry points ──────────────────────────────────────────────── */

#ifdef AGENTOS_TEST_HOST

/*
 * serial_pd_test_init — reset all state and register handlers.
 *
 * Called by the test harness before each group of tests.
 */
void serial_pd_test_init(void)
{
    hw_ready = false;
    line_baud = 115200;
    test_policy = (serial_transfer_policy_t){0};

    for (uint32_t i = 0; i < SERIAL_MAX_CLIENTS; i++) {
        clients[i].open      = false;
        clients[i].port_id   = 0;
        clients[i].flags     = 0;
        clients[i].rx_count  = 0;
        clients[i].tx_count  = 0;
        clients[i].err_flags = 0;
        clients[i].rx.head   = 0;
        clients[i].rx.tail   = 0;
    }

    sel4_server_init(&g_srv, 0 /* ep unused in tests */);
    sel4_server_register(&g_srv, MSG_SERIAL_OPEN,      handle_open,      (void *)0);
    sel4_server_register(&g_srv, MSG_SERIAL_CLOSE,     handle_close,     (void *)0);
    sel4_server_register(&g_srv, MSG_SERIAL_READ,      handle_read,      (void *)0);
    sel4_server_register(&g_srv, MSG_SERIAL_CONFIGURE, handle_configure, (void *)0);
}

/*
 * serial_pd_dispatch_one — exercise one IPC round-trip through the
 * sel4_server dispatch machinery without seL4.
 */
uint32_t serial_pd_dispatch_one(sel4_badge_t badge,
                                 const sel4_msg_t *req,
                                 sel4_msg_t *rep)
{
    *rep = (sel4_msg_t){0};
    rep->opcode = serial_header(req->opcode, req->opcode, req->length);
    if (rep->opcode == SEL4_ERR_OK) rep->opcode = serial_dispatch(badge, req, rep);
    return rep->opcode;
}

#else /* !AGENTOS_TEST_HOST — production build */

#define SERIAL_UART_IRQ_BADGE 0x1u
#define SERIAL_UART_IRQ_CAP \
    ((seL4_CPtr)(PD_IRQHANDLER_SLOT_BASE + 0u))

/*
 * Receive endpoint calls and the bound UART notification in one loop.  A
 * notification carries no reply capability, so the next wait must be Recv,
 * not ReplyRecv.  Endpoint badges minted by the root task have zero low bits;
 * bit 0 is reserved for PL011 IRQ 33.
 */
static void serial_pd_run(void)
{
    _Static_assert(sizeof(seL4_Word) == 8 && _SEL4_MR_COUNT == 8,
                   "PL011 request register layout");
    sel4_msg_t rep = {0};
    bool reply_pending = false;

    for (;;) {
        seL4_Word badge = 0u;
        seL4_MessageInfo_t info;

        if (reply_pending) {
            uint32_t label = serial_encode_reply(&rep, seL4_GetIPCBuffer()->msg);
            seL4_MessageInfo_t reply_info = seL4_MessageInfo_new(
                label, 0, 0, (seL4_Word)_SEL4_MR_COUNT);
#ifdef AGENTOS_LOG_RING_TEST
            switch (corrupt_receipt) {
            case 1: seL4_SetMR(1, seL4_GetMR(1) | (UINT64_C(1) << 32)); break;
            case 2: seL4_SetMR(0, UINT64_C(1) << 32); break;
            case 3: seL4_SetMR(7, 1); break;
            case 4: reply_info = seL4_MessageInfo_new(SEL4_ERR_BAD_ARG, 0, 0, 8); break;
            case 5: reply_info = seL4_MessageInfo_new(SEL4_ERR_OK, 0, 0, 3); break;
            }
            corrupt_receipt = 0;
#endif
#ifdef CONFIG_KERNEL_MCS
            info = seL4_ReplyRecv(g_srv.ep, reply_info, &badge,
                                  AGENTOS_IPC_REPLY_CAP);
#else
            info = seL4_ReplyRecv(g_srv.ep, reply_info, &badge);
#endif
        } else {
#ifdef CONFIG_KERNEL_MCS
            info = seL4_Recv(g_srv.ep, &badge, AGENTOS_IPC_REPLY_CAP);
#else
            info = seL4_Recv(g_srv.ep, &badge);
#endif
        }

        /* A bound signal can leave the previous IPC length in info.
         * This notification has exactly one source and a reserved badge. */
        if (badge == SERIAL_UART_IRQ_BADGE) {
            poll_hw_rx();
            seL4_IRQHandler_Ack(SERIAL_UART_IRQ_CAP);
            reply_pending = false;
            continue;
        }

        /* Replies always include the unused register tail. */
        rep = (sel4_msg_t){0};
        if (seL4_MessageInfo_get_length(info) != _SEL4_MR_COUNT ||
            seL4_MessageInfo_get_extraCaps(info) != 0u) {
            rep.opcode = SEL4_ERR_BAD_ARG;
        } else {
            seL4_Word op = seL4_GetMR(0), bytes = seL4_GetMR(1);
            rep.opcode = serial_header(seL4_MessageInfo_get_label(info), op, bytes);
            if (rep.opcode == SEL4_ERR_OK) {
                /* STATUS needs just the authorized slot. Avoid building a
                 * generic request, retaining the same badge and encoder. */
                if (op == MSG_SERIAL_STATUS) {
                    rep.opcode = serial_status(badge, (uint32_t)seL4_GetMR(2), &rep);
                    reply_pending = true;
                    continue;
                }
                if (op == MSG_SERIAL_WRITE) {
                    rep.opcode = serial_write(badge, seL4_GetMR(2), &rep);
                    reply_pending = true;
                    continue;
                }
                /* No accepted operation uses more than three little-endian
                 * u32 fields. Leave ignored bytes out of the request. */
                sel4_msg_t req = {.opcode = (uint32_t)op, .length = (uint32_t)bytes};
                seL4_Word first = seL4_GetMR(2);
                data_wr32(req.data, 0, (uint32_t)first);
                if (bytes >= 8) data_wr32(req.data, 4, (uint32_t)(first >> 32));
                if (bytes == 12) data_wr32(req.data, 8, (uint32_t)seL4_GetMR(3));
                rep.opcode = serial_dispatch((sel4_badge_t)badge, &req, &rep);
            }
        }
        reply_pending = true;
    }
}

/*
 * serial_pd_main — production entry point called by the root task boot
 * dispatcher.
 *
 * my_ep: listen endpoint capability (seL4 endpoint cap slot).
 * ns_ep: nameserver endpoint (0 = nameserver not yet available).
 *
 * This function NEVER RETURNS.
 */
void serial_pd_main(seL4_CPtr my_ep, seL4_CPtr ns_ep)
{
    dbg_puts("[serial_pd] starting — agentOS serial I/O service\n");

    /* Zero client table */
    for (uint32_t i = 0; i < SERIAL_MAX_CLIENTS; i++) {
        clients[i].open      = false;
        clients[i].port_id   = 0;
        clients[i].flags     = 0;
        clients[i].rx_count  = 0;
        clients[i].tx_count  = 0;
        clients[i].err_flags = 0;
        clients[i].rx.head   = 0;
        clients[i].rx.tail   = 0;
    }

    /* Initialise PL011 UART hardware if MMIO is mapped */
    if (uart_mmio_vaddr && pl011_init()) {
        hw_ready = true;
        seL4_IRQHandler_Ack(SERIAL_UART_IRQ_CAP);
        uint32_t remaining = PL011_WAIT_LIMIT;
        pl011_puts("[serial_pd] PL011 UART ready — 115200 8N1\n", &remaining);
    } else {
        dbg_puts("[serial_pd] WARNING: UART unavailable\n");
    }

    /* Self-register with nameserver so other PDs can discover "serial" */
    register_with_nameserver(ns_ep);

    dbg_puts("[serial_pd] ready — waiting for IPC\n");

    sel4_server_init(&g_srv, my_ep);
    sel4_server_register(&g_srv, MSG_SERIAL_OPEN,      handle_open,      (void *)0);
    sel4_server_register(&g_srv, MSG_SERIAL_CLOSE,     handle_close,     (void *)0);
    sel4_server_register(&g_srv, MSG_SERIAL_READ,      handle_read,      (void *)0);
    sel4_server_register(&g_srv, MSG_SERIAL_CONFIGURE, handle_configure, (void *)0);

    /* Enter the combined endpoint/IRQ dispatch loop — never returns. */
    serial_pd_run();
}

void pd_main(seL4_CPtr my_ep, seL4_CPtr ns_ep) { serial_pd_main(my_ep, ns_ep); }

#endif /* AGENTOS_TEST_HOST */
