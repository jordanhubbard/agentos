/*
 * agentOS Log Drain Protection Domain — E5-S1: raw seL4 IPC
 *
 * Drains per-PD log ring buffers through serial_pd.  Each PD writes log lines
 * into its own 4KB ring. AArch64 root-provisioned clients Signal the drain;
 * legacy host/reduced-target tests retain the old IPC registration path.
 *
 * Ring layout (per PD, 4KB each):
 *   [0..3]     magic (LOG_RING_MAGIC)
 *   [4..7]     incomplete writes (legacy registration stores pd_id)
 *   [8..11]    head  (write offset, updated by PD)
 *   [12..15]   tail  (read offset, updated by log_drain)
 *   [16..4095] circular character buffer (4080 bytes)
 *
 * IPC Protocol (raw seL4, sel4_server_t dispatch):
 *   Opcode in req->opcode:
 *     OP_LOG_WRITE  (0x87) - data[0..3]=slot, data[4..7]=pd_id
 *     OP_LOG_STATUS (0x86) - reply: data[0..3]=ring_count, data[4..11]=total_bytes
 *
 * Entry point:
 *   void log_drain_main(seL4_CPtr my_ep, seL4_CPtr ns_ep, seL4_CPtr serial_ep)
 *
 * Priority: 160 (above workers/agents, below eventbus — drain promptly)
 * Mode: passive (only runs when called via seL4 IPC)
 *
 * Copyright (c) 2026 The agentOS Project
 * SPDX-License-Identifier: BSD-2-Clause
 */

/* ── Conditional compilation ───────────────────────────────────────────────── */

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
typedef unsigned long long sel4_badge_t;

typedef struct {
    uint32_t opcode;
    uint32_t length;
    uint8_t  data[48];
} sel4_msg_t;

#define SEL4_ERR_OK          0u
#define SEL4_ERR_INVALID_OP  1u
#define SEL4_ERR_BAD_ARG     4u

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

/* A linked driver harness can exercise the actual serial request/reply path. */
#ifdef LOG_DRAIN_TEST_CALL
void LOG_DRAIN_TEST_CALL(seL4_CPtr ep, const sel4_msg_t *req, sel4_msg_t *rep);
#define sel4_call LOG_DRAIN_TEST_CALL
#else
/* Default stub for ring-only host tests. */
static inline void sel4_call(seL4_CPtr ep, const sel4_msg_t *req, sel4_msg_t *rep)
{
    (void)ep; (void)req;
    /* In tests, simulate SERIAL_OK reply so serial_ready stays usable */
    rep->opcode = 0; /* SERIAL_OK */
    rep->data[0] = 0; rep->data[1] = 0; rep->data[2] = 0; rep->data[3] = 0; /* ok=0 */
    rep->data[4] = 1; rep->data[5] = 0; rep->data[6] = 0; rep->data[7] = 0; /* slot=1 */
    rep->length = 8;
}
#endif

/* seL4_DebugPutChar stub */
static inline void seL4_DebugPutChar(char c) { (void)c; }

#else /* !AGENTOS_TEST_HOST — production build */

#include <stdint.h>
#include <stdbool.h>
#include "sel4_server.h"    /* sel4_server_t, sel4_server_init/register/run */
#include "sel4_client.h"    /* sel4_client_t, sel4_client_call */
#include "sel4_ipc.h"       /* sel4_msg_t, sel4_badge_t, SEL4_ERR_* */
#include "system_desc.h"
#include <sel4/sel4.h>      /* seL4_DebugPutChar */
#ifdef AGENTOS_LOG_RINGS
#include <platform/log_ring.h>
#include "contracts/serial_output_frame.h"
#endif

#endif /* AGENTOS_TEST_HOST */

/* ── Contract opcodes ──────────────────────────────────────────────────────── */

#ifndef OP_LOG_WRITE
#define OP_LOG_WRITE   0x87u   /* register ring + drain */
#endif
#ifndef OP_LOG_STATUS
#define OP_LOG_STATUS  0x86u   /* return ring_count + total_bytes */
#endif

/* Nameserver opcode (used to self-register at startup) */
#ifndef OP_NS_REGISTER
#define OP_NS_REGISTER 0xD0u
#endif
#ifndef NS_OK
#define NS_OK 0u
#endif
#ifndef NS_NAME_MAX
#define NS_NAME_MAX 32
#endif

/* Serial service opcodes */
#ifndef MSG_SERIAL_OPEN
#define MSG_SERIAL_OPEN  0x2001u
#endif
#ifndef MSG_SERIAL_WRITE
#define MSG_SERIAL_WRITE 0x2003u
#endif
#ifndef SERIAL_OK
#define SERIAL_OK 0u
#endif
#include "../../kernel/agentos-root-task/include/contracts/serial_limits.h"
#ifndef SERIAL_MAX_CLIENTS
#define SERIAL_MAX_CLIENTS 8u
#endif
/* Per-slot transfer-page layout; mirrors contracts/serial_contract.h. */
#ifndef SERIAL_SHMEM_SLOT_STRIDE
#define SERIAL_SHMEM_SLOT_STRIDE 512u
#define SERIAL_SHMEM_SLOT_OFFSET(slot) ((uint32_t)(slot) * SERIAL_SHMEM_SLOT_STRIDE)
#endif

/* ── Ring buffer constants ─────────────────────────────────────────────────── */

#ifndef LOG_RING_MAGIC
#define LOG_RING_MAGIC    0xC0DE4D55u
#endif
#ifdef AGENTOS_LOG_RINGS
#define MAX_LOG_RINGS     AOS_LOG_CLIENTS
#else
#define MAX_LOG_RINGS     16
#endif
#define RING_SIZE         4096
#define RING_HEADER_SIZE  16
#define RING_BUF_SIZE     (RING_SIZE - RING_HEADER_SIZE)

/* ── Ring header layout (matches log_ring_header_t in agentos.h) ─────────── */

typedef struct {
    uint32_t magic;
    uint32_t pd_id;
    uint32_t head;   /* write offset (PD writes) */
    uint32_t tail;   /* read offset  (log_drain writes) */
} ld_ring_header_t;

/* ── Per-ring state ──────────────────────────────────────────────────────── */

typedef struct {
    bool     active;
    uint32_t pd_id;
    uint32_t slot;
    uint32_t line_pos;
    uint32_t last_loss;
    char     line_buf[256];
    uint64_t bytes_total;
} log_ring_state_t;

/* ── Module state ─────────────────────────────────────────────────────────── */

/*
 * log_drain_rings_vaddr — base virtual address of the shared log ring region.
 * In production this is set by the root task before calling log_drain_main().
 * In test builds it is set directly by the test harness.
 */
uintptr_t log_drain_rings_vaddr;

/*
 * serial_shmem_vaddr — shared memory for serial_pd I/O transfer.
 * Set by the root task in production; in test builds set to 0 (unused).
 */
#ifdef AGENTOS_TEST_HOST
uintptr_t serial_shmem_vaddr;
#else
uintptr_t serial_shmem_vaddr = 0x10005000UL;
#endif

static log_ring_state_t ring_states[MAX_LOG_RINGS];
static uint32_t         ring_count  = 0;
static uint64_t         total_bytes = 0;

/* Serial output state */
static uint32_t  serial_slot  = (uint32_t)-1;
static bool      serial_ready = false;
static uint32_t unconfirmed;
#ifdef AGENTOS_LOG_RING_TEST
static bool reject_next_slot;
static bool saw_bad_slot;
static bool saw_partial_write;
#endif
static seL4_CPtr g_serial_ep  = 0;

/* Server instance */
static sel4_server_t g_srv;

/* ── PD name table ─────────────────────────────────────────────────────────── */

static const struct { uint32_t id; const char *name; } pd_names[] = {
    { 0,  "controller" },
    { 1,  "event_bus"  },
    { 2,  "init_agent" },
    { 3,  "agentfs"    },
    { 4,  "vibe_engine"},
    { 5,  "worker_0"   },
    { 6,  "worker_1"   },
    { 7,  "worker_2"   },
    { 8,  "worker_3"   },
    { 9,  "swap_slot_0"},
    { 10, "swap_slot_1"},
    { 11, "swap_slot_2"},
    { 12, "swap_slot_3"},
    { 13, "log_drain"  },
    { 14, "guest_vmm_primary"  },
    { 15, "fault_hndlr"},
};
#define NUM_PD_NAMES (sizeof(pd_names) / sizeof(pd_names[0]))

/* ── Data-field helpers (little-endian uint32 / uint64 in sel4_msg_t.data) ── */

static inline uint32_t data_rd32(const uint8_t *d, int off)
{
    return (uint32_t)d[off    ]
         | ((uint32_t)d[off+1] <<  8)
         | ((uint32_t)d[off+2] << 16)
         | ((uint32_t)d[off+3] << 24);
}

static inline void data_wr32(uint8_t *d, int off, uint32_t v)
{
    d[off  ] = (uint8_t)(v      );
    d[off+1] = (uint8_t)(v >>  8);
    d[off+2] = (uint8_t)(v >> 16);
    d[off+3] = (uint8_t)(v >> 24);
}

#ifndef AGENTOS_LOG_RINGS
static inline void data_wr64(uint8_t *d, int off, uint64_t v)
{
    data_wr32(d, off,     (uint32_t)(v & 0xFFFFFFFFu));
    data_wr32(d, off + 4, (uint32_t)(v >> 32));
}
#endif

/* ── Ring accessors ─────────────────────────────────────────────────────────── */

static volatile ld_ring_header_t *get_ring(uint32_t slot)
{
    return (volatile ld_ring_header_t *)
        (log_drain_rings_vaddr + (slot * RING_SIZE));
}

static volatile char *get_ring_buf(uint32_t slot)
{
    return (volatile char *)
        (log_drain_rings_vaddr + (slot * RING_SIZE) + RING_HEADER_SIZE);
}

/* ── PD name lookup ─────────────────────────────────────────────────────────── */

static const char *pd_name_for(uint32_t pd_id)
{
#ifdef AGENTOS_LOG_RINGS
    const aos_log_config_t *config = (const void *)AOS_LOG_CONFIG_VA;
    return pd_id < config->count ? config->clients[pd_id].name : "unknown";
#else
    for (uint32_t i = 0; i < NUM_PD_NAMES; i++) {
        if (pd_names[i].id == pd_id) return pd_names[i].name;
    }
    return "unknown";
#endif
}

/* ── Ring state helpers ─────────────────────────────────────────────────────── */

static log_ring_state_t *find_ring_state(uint32_t pd_id)
{
    for (uint32_t i = 0; i < ring_count; i++) {
        if (ring_states[i].active && ring_states[i].pd_id == pd_id)
            return &ring_states[i];
    }
    return NULL;
}

static log_ring_state_t *get_or_create_ring_state(uint32_t pd_id, uint32_t slot)
{
    log_ring_state_t *s = find_ring_state(pd_id);
    if (s) return s->slot == slot ? s : NULL;
    if (ring_count >= MAX_LOG_RINGS) return NULL;
    s = &ring_states[ring_count++];
    s->active      = true;
    s->pd_id       = pd_id;
    s->slot        = slot;
    s->line_pos    = 0;
    s->last_loss   = 0;
    s->bytes_total = 0;
    return s;
}

/* ── Debug output (no-libc, bare-metal) ─────────────────────────────────────── */

static void dbg_puts(const char *s)
{
#ifdef CONFIG_PRINTING
    for (; *s; s++)
        seL4_DebugPutChar(*s);
#else
    (void)s;
#endif
}

/* ── Serial output ─────────────────────────────────────────────────────────── */

/*
 * Only OPEN and WRITE use this path. Callers also validate the returned
 * slot or byte count against the request before treating it as success.
 */
static bool serial_output_call(const sel4_msg_t *req, sel4_msg_t *rep)
{
#if defined(AGENTOS_LOG_RINGS) && !defined(AGENTOS_TEST_HOST)
    _Static_assert(sizeof(seL4_Word) == 8 && _SEL4_MR_COUNT == 8 &&
                   __BYTE_ORDER__ == __ORDER_LITTLE_ENDIAN__, "Arm serial transport");
    /* OPEN and WRITE take at most one data word. Send the full fixed
     * request, including a cleared tail after every prior reply. */
    seL4_Word op = req->opcode, len = req->length, data, spare = 0;
    __builtin_memcpy(&data, req->data, sizeof(data));
    for (unsigned i = 4; i < 8; ++i) seL4_SetMR(i, 0);
    seL4_MessageInfo_t info = seL4_CallWithMRs(g_serial_ep,
        seL4_MessageInfo_new(req->opcode, 0, 0, 8), &op, &len, &data, &spare);
    const uint64_t mr[8] = {op, len, data, spare, seL4_GetMR(4),
        seL4_GetMR(5), seL4_GetMR(6), seL4_GetMR(7)};
    if (!serial_output_frame_valid(seL4_MessageInfo_get_label(info),
            seL4_MessageInfo_get_length(info), seL4_MessageInfo_get_extraCaps(info),
            seL4_MessageInfo_get_capsUnwrapped(info), mr)) return false;
    rep->opcode = (uint32_t)op;
    rep->length = (uint32_t)len;
    __builtin_memcpy(rep->data, &data, sizeof(data));
#else
    sel4_call(g_serial_ep, req, rep);
#endif
    return true;
}

/* Open port zero on first use. A failed open leaves the fallback in place. */
static void try_serial_init(void)
{
    if (serial_ready || !g_serial_ep || !serial_shmem_vaddr) return;

    sel4_msg_t req = {0}, rep = {0};
    req.opcode = MSG_SERIAL_OPEN;
    req.length = 4;
    data_wr32(req.data, 0, 0);   /* port_id 0; opcode is not part of data */

    if (!serial_output_call(&req, &rep)) return;

    uint32_t ok   = data_rd32(rep.data, 0);
    uint32_t slot = data_rd32(rep.data, 4);

    if (rep.opcode == SEL4_ERR_OK && rep.length == 8u &&
        ok == SERIAL_OK && slot < SERIAL_MAX_CLIENTS) {
        serial_slot  = slot;
        serial_ready = true;
    }
}

static char *uart_tx_slot(void)
{
    return (char *)serial_shmem_vaddr + SERIAL_SHMEM_SLOT_OFFSET(serial_slot);
}

/* Synchronous write. Do not touch the slot again until the call returns. */
static bool uart_send_slot(uint32_t n)
{
    sel4_msg_t req = {0}, rep = {0};
    req.opcode = MSG_SERIAL_WRITE;
    req.length = 8;
    data_wr32(req.data, 0, serial_slot);
    data_wr32(req.data, 4, n);
#ifdef AGENTOS_LOG_RING_TEST
    bool injected = reject_next_slot;
    if (injected) {
        /* Change only the IPC field, never the transfer page offset. */
        reject_next_slot = false;
        data_wr32(req.data, 0, SERIAL_MAX_CLIENTS);
    }
#endif
    if (!serial_output_call(&req, &rep)) return false;
#ifdef AGENTOS_LOG_RING_TEST
    if (rep.opcode == SEL4_ERR_BUSY && rep.length == 8u &&
        data_rd32(rep.data, 0) == SERIAL_ERR_UNAVAILABLE &&
        data_rd32(rep.data, 4) == 2u)
        saw_partial_write = true;
    if (injected)
        saw_bad_slot = rep.opcode == SEL4_ERR_BAD_ARG && rep.length == 4u &&
            data_rd32(rep.data, 0) == SERIAL_ERR_BAD_SLOT;
#endif
    return rep.opcode == SEL4_ERR_OK && rep.length == 8u &&
           data_rd32(rep.data, 0) == SERIAL_OK && data_rd32(rep.data, 4) == n;
}

static bool uart_emit(const char *s)
{
    char *shmem = uart_tx_slot();
    while (*s) {
        uint32_t n = 0;
        while (n < SERIAL_COLLECTOR_WRITE_BYTES && s[n]) {
            shmem[n] = s[n];
            ++n;
        }
        if (!uart_send_slot(n)) return false;
        s += n;
    }
    return true;
}

/* Do not replay a partially transmitted line. Make at most one attempt
 * to report accumulated loss per message, even on a broken channel. */
static void uart_puts(const char *s)
{
    if (!serial_ready) try_serial_init();
    if (!serial_ready) {
        dbg_puts(s);
    } else {
        if (unconfirmed) {
            char notice[] = "\n[log_drain] unconfirmed serial messages=0x00000000\n";
            for (unsigned i = 0; i < 8; ++i)
                notice[sizeof(notice) - 3 - i] =
                    "0123456789abcdef"[(unconfirmed >> (4*i)) & 15u];
            if (!uart_emit(notice)) goto dropped;
            unconfirmed = 0;
        }
        if (uart_emit(s)) return;
    }
dropped:
    if (unconfirmed != UINT32_MAX) ++unconfirmed;
}

static uint32_t uart_tag(char *output, const char *pd_name)
{
    const char *parts[] = {"\033[36m[", pd_name, "]\033[0m "};
    uint32_t used = 0;
    for (unsigned p = 0; p < 3; p++)
        for (const char *s = parts[p]; *s && used < SERIAL_COLLECTOR_WRITE_BYTES; s++)
            output[used++] = *s;
    return used;
}

static void uart_tagged_line(const char *pd_name, const char *line)
{
    /* Opening the channel or reporting loss can itself use the slot.
     * Keep the line private until those operations have completed. */
    char local[SERIAL_COLLECTOR_WRITE_BYTES + 1];
    bool direct = serial_ready && !unconfirmed;
    char *output = direct ? uart_tx_slot() : local;
    uint32_t used = uart_tag(output, pd_name);
    while (*line && used < SERIAL_COLLECTOR_WRITE_BYTES) output[used++] = *line++;
    if (used < SERIAL_COLLECTOR_WRITE_BYTES) output[used++] = '\n';
    if (direct) {
        if (!uart_send_slot(used)) unconfirmed = 1;
    } else {
        local[used] = 0;
        uart_puts(local);
    }
}

/* ── Ring drain ─────────────────────────────────────────────────────────────── */

/* A wake can represent many producers. Freeze the cursors on first
 * service and finish every snapshot before waiting for another wake.
 * Keep pending cursors private even if a producer rewrites its header. */
enum { RECORDS_PER_TURN = 4 };
typedef struct {
    uint32_t head, tail, drained;
    bool discontinuity;
} drain_cursor_t;

static bool begin_drain(uint32_t slot, log_ring_state_t *rs, drain_cursor_t *cursor)
{
    volatile ld_ring_header_t *hdr = get_ring(slot);
    if (hdr->magic != LOG_RING_MAGIC) return false;
    cursor->discontinuity = false;
    cursor->drained = 0;

#ifdef AGENTOS_LOG_RINGS
    // Attribution always comes from the read-only configuration. Report at
    // most once per scan, even for a forged or wrapped producer counter.
    volatile aos_log_ring_t *ring = (volatile aos_log_ring_t *)hdr;
    uint32_t lost = __atomic_load_n(&ring->lost_writes, __ATOMIC_ACQUIRE);
    cursor->discontinuity = lost != rs->last_loss;
    if (cursor->discontinuity) {
        char notice[] = "producer reports incomplete writes=0x00000000";
        for (unsigned i = 0; i < 8; i++)
            notice[sizeof(notice) - 2 - i] = "0123456789abcdef"[(lost >> (4*i)) & 15u];
        rs->last_loss = lost;
        rs->line_pos = 0;
        uart_tagged_line(pd_name_for(rs->pd_id), notice);
    }
#endif
    cursor->head = __atomic_load_n(&hdr->head, __ATOMIC_ACQUIRE);
    cursor->tail = __atomic_load_n(&hdr->tail, __ATOMIC_RELAXED);
    return cursor->head < RING_BUF_SIZE && cursor->tail < RING_BUF_SIZE;
}

/* Return true only when there are more bytes in this snapshot. */
static bool drain_turn(uint32_t slot, log_ring_state_t *rs, drain_cursor_t *cursor)
{
    volatile char *buf = get_ring_buf(slot);
    const char *name = pd_name_for(rs->pd_id);
    uint32_t tail = cursor->tail;
    unsigned remaining = RECORDS_PER_TURN;
    if (!cursor->drained && cursor->discontinuity) remaining--;

    while (tail != cursor->head && remaining) {
        /* begin_drain bounded this private cursor. Never reload an
         * untrusted shared offset between turns of the same snapshot. */
        /* A previous fragment is private to this ring. OPEN and loss
         * notices also need the transfer slot, so keep those paths private. */
        char *output = rs->line_buf;
        uint32_t prefix = 0;
        if (!rs->line_pos && serial_ready && !unconfirmed) {
            char *tx = uart_tx_slot();
            prefix = uart_tag(tx, name);
            if (prefix + sizeof(rs->line_buf) <= SERIAL_COLLECTOR_WRITE_BYTES)
                output = tx + prefix;
        }
        uint32_t n = rs->line_pos;
        char c;
        do {
            c = buf[tail];
            if (++tail == RING_BUF_SIZE) tail = 0;
            cursor->drained++;
            if (c == '\n') break;
            /* Read each untrusted byte once, including controls and NUL. */
            output[n++] = ((unsigned char)c < 32 || c == 127) ? '?' : c;
        } while (tail != cursor->head && n < sizeof(rs->line_buf) - 1);
        if (c != '\n' && n < sizeof(rs->line_buf) - 1) {
            /* No WRITE yet. The next producer may reuse the slot. */
            if (output != rs->line_buf) __builtin_memcpy(rs->line_buf, output, n);
            rs->line_pos = n;
            break;
        }
        if (output == rs->line_buf) {
            output[n] = '\0';
            uart_tagged_line(name, output);
        } else {
            output[n] = '\n';
            if (!uart_send_slot(prefix + n + 1)) unconfirmed = 1;
        }
        remaining--;
        rs->line_pos = 0;
    }

    cursor->tail = tail;
    if (tail != cursor->head) return true;

#ifdef AGENTOS_LOG_RINGS
    /* An oversized append may leave a final fragment without a newline.
     * The count cannot identify the precise byte where loss occurred.
     * Never prepend that ambiguous suffix to the next drain's record. */
    if (cursor->discontinuity) rs->line_pos = 0;
#endif
    __atomic_store_n(&get_ring(slot)->tail, tail, __ATOMIC_RELEASE);
    rs->bytes_total += cursor->drained;
    total_bytes     += cursor->drained;
    return false;
}

#ifndef AGENTOS_LOG_RINGS
static uint32_t drain_ring(uint32_t slot, log_ring_state_t *rs)
{
    drain_cursor_t cursor;
    if (!begin_drain(slot, rs, &cursor)) return 0;
    while (drain_turn(slot, rs, &cursor)) {}
    return cursor.drained;
}
#endif

#ifdef AGENTOS_LOG_FAIRNESS_TEST
/* Synchronize the first scan only. Coalesced notifications may arrive
 * before both writers run. Each writer signals its own final append. */
static bool pressure_name(const char *name, const char *expected)
{
    while (*expected && *expected == *name) { name++; expected++; }
    return *name == *expected;
}

static bool pressure_ready(void)
{
    static bool started;
    if (started) return true;
    bool busy = false, peer = false;
    for (uint32_t i = 0; i < ring_count; i++) {
        const char *name = pd_name_for(ring_states[i].pd_id);
        volatile aos_log_ring_t *ring = (volatile void *)get_ring(ring_states[i].slot);
        if (pressure_name(name, "operator_session"))
            busy = __atomic_load_n(&ring->lost_writes, __ATOMIC_ACQUIRE) != 0;
        if (pressure_name(name, "cc_pd"))
            peer = __atomic_load_n(&ring->head, __ATOMIC_ACQUIRE) != ring->tail;
    }
    started = busy && peer;
    return started;
}
#endif

static void drain_all(void)
{
#ifdef AGENTOS_LOG_FAIRNESS_TEST
    if (!pressure_ready()) return;
#endif
    /* Single collector. Keep the per-ring workspace off the PD stack. */
    static drain_cursor_t cursors[MAX_LOG_RINGS];
    uint32_t pending[MAX_LOG_RINGS];
    uint32_t count = 0;
    for (uint32_t i = 0; i < ring_count; i++) {
        log_ring_state_t *rs = &ring_states[i];
        if (rs->active && begin_drain(rs->slot, rs, &cursors[i]) &&
            drain_turn(rs->slot, rs, &cursors[i]))
            pending[count++] = i;
    }
    while (count) {
        uint32_t next = 0;
        for (uint32_t j = 0; j < count; j++) {
            uint32_t i = pending[j];
            log_ring_state_t *rs = &ring_states[i];
            if (drain_turn(rs->slot, rs, &cursors[i])) pending[next++] = i;
        }
        count = next;
    }
}

/* ── Ring initialisation ────────────────────────────────────────────────────── */

static void init_rings(void)
{
    for (uint32_t i = 0; i < MAX_LOG_RINGS; i++) {
        volatile ld_ring_header_t *hdr = get_ring(i);
        hdr->magic = 0;
        hdr->pd_id = 0;
        hdr->head  = 0;
        hdr->tail  = 0;
    }
}

static void register_ring(uint32_t slot, uint32_t pd_id)
{
    volatile ld_ring_header_t *hdr = get_ring(slot);
    hdr->magic = LOG_RING_MAGIC;
    hdr->pd_id = pd_id;
    hdr->head  = 0;
    hdr->tail  = 0;

    get_or_create_ring_state(pd_id, slot);

    uart_puts("\033[32m[+] log_drain: ");
    uart_puts(pd_name_for(pd_id));
    uart_puts(" registered\033[0m\n");
}

/* ── IPC handlers ────────────────────────────────────────────────────────────
 *
 * Signature: uint32_t handler(sel4_badge_t, const sel4_msg_t *, sel4_msg_t *, void *)
 *
 * OP_LOG_WRITE request data layout (sel4_msg_t.data[]):
 *   data[0..3]  = slot   (uint32_t, little-endian)
 *   data[4..7]  = pd_id  (uint32_t, little-endian)
 *
 * OP_LOG_WRITE reply data layout:
 *   data[0..3]  = ok / error code (0 = success)
 *
 * OP_LOG_STATUS reply data layout:
 *   data[0..3]  = ring_count   (uint32_t)
 *   data[4..11] = total_bytes  (uint64_t, little-endian)
 */

static uint32_t handle_log_write(sel4_badge_t badge,
                                  const sel4_msg_t *req,
                                  sel4_msg_t *rep,
                                  void *ctx)
{
#ifdef AGENTOS_LOG_RINGS
    (void)badge; (void)req; (void)ctx;
    rep->length = 0;
    return SEL4_ERR_INVALID_OP; /* Identities/slots come only from root. */
#else
    (void)badge; (void)ctx;

    uint32_t slot  = data_rd32(req->data, 0);
    uint32_t pd_id = data_rd32(req->data, 4);

    rep->length = 4;

    if (slot >= MAX_LOG_RINGS) {
        data_wr32(rep->data, 0, 1u); /* LOG_DRAIN_ERR_BAD_SLOT */
        return SEL4_ERR_BAD_ARG;
    }

    if (!log_drain_rings_vaddr) {
        data_wr32(rep->data, 0, 3u); /* LOG_DRAIN_ERR_NOT_MAPPED */
        return SEL4_ERR_BAD_ARG;
    }

    volatile ld_ring_header_t *hdr = get_ring(slot);
    if (hdr->magic != LOG_RING_MAGIC) {
        register_ring(slot, pd_id);
    } else {
        /*
         * Ring header was already initialised (e.g. by the calling PD before
         * the first IPC, or by a previous log_drain_test_init pass).  Ensure
         * we have a ring_state entry for this pd_id even when we skip the
         * full register_ring path.
         */
        get_or_create_ring_state(pd_id, slot);
    }

    log_ring_state_t *rs = find_ring_state(pd_id);
    if (!rs || rs->slot != slot || hdr->head >= RING_BUF_SIZE || hdr->tail >= RING_BUF_SIZE) {
        data_wr32(rep->data, 0, 1u);
        return SEL4_ERR_BAD_ARG;
    }
    drain_ring(slot, rs);

    data_wr32(rep->data, 0, 0u); /* ok */
    return SEL4_ERR_OK;
#endif
}

static uint32_t handle_log_status(sel4_badge_t badge,
                                   const sel4_msg_t *req,
                                   sel4_msg_t *rep,
                                   void *ctx)
{
    (void)badge; (void)req; (void)ctx;

#ifdef AGENTOS_LOG_RINGS
    /* A producer endpoint does not grant visibility into other producers. */
    rep->length = 0;
    return SEL4_ERR_INVALID_OP;
#else
    data_wr32(rep->data, 0, ring_count);
    data_wr64(rep->data, 4, total_bytes);
    rep->length = 12;
    return SEL4_ERR_OK;
#endif
}

/* ── Nameserver self-registration ───────────────────────────────────────────── */

static void register_with_nameserver(seL4_CPtr ns_ep)
{
    if (!ns_ep) return;

    /*
     * OP_NS_REGISTER request data layout (matching nameserver.c handle_register):
     *   data[0..3]   = channel_id  (use 0 — log_drain does not have a static channel)
     *   data[4..7]   = pd_id       (13 = log_drain TRACE_PD)
     *   data[8..11]  = cap_classes (0 — log_drain is a system utility, no cap class)
     *   data[12..15] = version     (1)
     *   data[16..47] = name        (NS_NAME_MAX = 32 bytes)
     */
    sel4_msg_t req, rep;
    req.opcode = OP_NS_REGISTER;

    data_wr32(req.data,  0, 0u);    /* channel_id */
    data_wr32(req.data,  4, 13u);   /* pd_id = TRACE_PD_LOG_DRAIN */
    data_wr32(req.data,  8, 0u);    /* cap_classes */
    data_wr32(req.data, 12, 1u);    /* version */

    /* Copy service name "log_drain" into data[16..47] */
    const char *name = "log_drain";
    int i = 0;
    for (; name[i] && (16 + i) < 48; i++)
        req.data[16 + i] = (uint8_t)name[i];
    for (; (16 + i) < 48; i++)
        req.data[16 + i] = 0;

    req.length = 48;

    sel4_call(ns_ep, &req, &rep);
    /* Ignore return value — if nameserver is not yet up, continue anyway */
}

/* ── Test-host entry points ─────────────────────────────────────────────────── */

#ifdef AGENTOS_TEST_HOST

/*
 * log_drain_test_init — reset all state and register handlers.
 *
 * Called by the test harness before each group of tests.  Requires
 * log_drain_rings_vaddr to be set by the test to a valid buffer.
 */
void log_drain_test_init(void)
{
    ring_count      = 0;
    total_bytes     = 0;
    serial_slot     = (uint32_t)-1;
    serial_ready    = false;
    unconfirmed     = 0;
    g_serial_ep     = 0;

    for (uint32_t i = 0; i < MAX_LOG_RINGS; i++) {
        ring_states[i].active      = false;
        ring_states[i].pd_id       = 0;
        ring_states[i].bytes_total = 0;
    }

    if (log_drain_rings_vaddr) init_rings();

    sel4_server_init(&g_srv, 0 /* ep unused in tests */);
    sel4_server_register(&g_srv, OP_LOG_WRITE,  handle_log_write,  (void *)0);
    sel4_server_register(&g_srv, OP_LOG_STATUS, handle_log_status, (void *)0);
}

/*
 * log_drain_dispatch_one — exercise one IPC round-trip through the
 * sel4_server dispatch machinery without seL4.
 */
uint32_t log_drain_dispatch_one(sel4_badge_t badge,
                                 const sel4_msg_t *req,
                                 sel4_msg_t *rep)
{
    return sel4_server_dispatch(&g_srv, badge, req, rep);
}

#else /* !AGENTOS_TEST_HOST — production build */

/*
 * log_drain_main — production entry point called by the root task boot
 * dispatcher.
 *
 * my_ep:     listen endpoint capability (seL4 endpoint cap slot).
 * ns_ep:     nameserver endpoint (0 = nameserver not yet available).
 * serial_ep: serial_pd endpoint for UART output (0 disables hardware output).
 *
 * This function NEVER RETURNS.
 */
void log_drain_main(seL4_CPtr my_ep, seL4_CPtr ns_ep, seL4_CPtr serial_ep)
{
    g_serial_ep = serial_ep;

    ring_count  = 0;
    total_bytes = 0;
    for (uint32_t i = 0; i < MAX_LOG_RINGS; i++) {
        ring_states[i].active      = false;
        ring_states[i].pd_id       = 0;
        ring_states[i].bytes_total = 0;
    }

#ifdef AGENTOS_LOG_RINGS
    const aos_log_config_t *config = (const void *)AOS_LOG_CONFIG_VA;
    if (config->magic != AOS_LOG_CONFIG_MAGIC || config->version != AOS_LOG_VERSION ||
        config->role != AOS_LOG_SERVER || config->count > MAX_LOG_RINGS) return;
    for (uint32_t i = 0; i < config->count; i++)
        if (config->clients[i].enabled) get_or_create_ring_state(i, i);
#else
    if (log_drain_rings_vaddr) init_rings();
#endif

#ifdef AGENTOS_LOG_RING_TEST
    /* Qualification only. Reuse one badge and one slot, then allow
     * normal startup to reopen raw port zero. */
    const uint32_t ports[] = { 1, 9, 10, 99, 100, 110, UINT32_MAX };
    for (unsigned j = 0; j < sizeof(ports) / sizeof(ports[0]); ++j) {
        sel4_msg_t open = {.opcode = MSG_SERIAL_OPEN, .length = 4}, rep = {0};
        data_wr32(open.data, 0, ports[j]);
        if (!serial_output_call(&open, &rep) || rep.opcode != SEL4_ERR_OK ||
            rep.length != 8 || data_rd32(rep.data, 0) != SERIAL_OK) return;
        serial_slot = data_rd32(rep.data, 4);
        if (serial_slot >= SERIAL_MAX_CLIENTS || !uart_emit("port probe\n")) return;
        sel4_msg_t close = {.opcode = MSG_SERIAL_CLOSE, .length = 4};
        data_wr32(close.data, 0, serial_slot);
        sel4_call(g_serial_ep, &close, &rep);
        if (rep.opcode != SEL4_ERR_OK || rep.length != 4 ||
            data_rd32(rep.data, 0) != SERIAL_OK) return;
        serial_slot = (uint32_t)-1;
    }
#endif
    uart_puts("[log_drain] starting — agentOS log drain\n");
#ifdef AGENTOS_LOG_RING_TEST
    if (!serial_ready || unconfirmed) return;
    uart_puts("TX!");
    if (!saw_partial_write || unconfirmed != 1) return;
    uart_puts("[log_drain] partial TX receipt verified and output recovered\n");
    if (unconfirmed) return;
    for (char i = '1'; i <= '5'; ++i) {
        char probe[] = "ACK0";
        probe[3] = i;
        uart_puts(probe);
        if (unconfirmed != 1) return;
    }
    uart_puts("[log_drain] five malformed receipts rejected and output recovered\n");
    if (unconfirmed) return;
    reject_next_slot = true;
    uart_puts("[log_drain] invalid serial slot accepted\n");
    if (!saw_bad_slot || unconfirmed != 1) return;
#endif

    /* Self-register with nameserver so other PDs can locate us */
    register_with_nameserver(ns_ep);

    uart_puts("[log_drain] ready — waiting for PD ring registrations\n");

    sel4_server_init(&g_srv, my_ep);
    sel4_server_register(&g_srv, OP_LOG_WRITE,  handle_log_write,  (void *)0);
    sel4_server_register(&g_srv, OP_LOG_STATUS, handle_log_status, (void *)0);

    /* Notifications carry no caller/reply object. Classify before decoding
     * registers and never reply to a notification as if it were an IPC call. */
#ifdef AGENTOS_LOG_RINGS
    drain_all();
#if defined(AGENTOS_LOG_ISOLATION_PROBE) && AGENTOS_LOG_ISOLATION_PROBE == 4
    /* Test only. Root validates this write and leaves the TCB faulted. */
    *(volatile uint8_t *)(uintptr_t)AOS_LOG_CONFIG_VA = 0x5a;
#endif
    for (;;) {
        seL4_Word badge = 0;
#ifdef CONFIG_KERNEL_MCS
        seL4_MessageInfo_t info = seL4_Recv(my_ep, &badge, AGENTOS_IPC_REPLY_CAP);
#else
        seL4_MessageInfo_t info = seL4_Recv(my_ep, &badge);
#endif
        if (badge == AOS_LOG_WAKE) { drain_all(); continue; }
        sel4_msg_t req = {0}, rep = {0};
        if (seL4_MessageInfo_get_length(info) == _SEL4_MR_COUNT)
            _sel4_mrs_to_msg(&req);
        sel4_server_dispatch(&g_srv, badge, &req, &rep);
        _sel4_msg_to_mrs(&rep);
        seL4_MessageInfo_t result = seL4_MessageInfo_new(rep.opcode, 0, 0, _SEL4_MR_COUNT);
#ifdef CONFIG_KERNEL_MCS
        seL4_Send(AGENTOS_IPC_REPLY_CAP, result);
#else
        seL4_Reply(result);
#endif
    }
#else
    sel4_server_run(&g_srv);
#endif
}

void pd_main(seL4_CPtr my_ep, seL4_CPtr ns_ep)
{
    log_drain_main(my_ep, ns_ep, PD_CNODE_SLOT_SERIAL_EP);
}

#endif /* AGENTOS_TEST_HOST */
