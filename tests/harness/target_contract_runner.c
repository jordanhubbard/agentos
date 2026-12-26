/*
 * target_contract_runner.c — on-target seL4 contract TAP runner (agentos-0h4)
 *
 * The AArch64 test image starts this client PD with endpoint caps for
 * EventBus, the serial mux and log_drain. EventBus and log_drain use
 * the shared Microkit-style contract suites. The UART mux speaks the
 * raw sel4_msg_t contract. See tests/TARGET_TESTS.md.
 *
 * Output: TAP version 14 on the serial console, terminated by the
 * "TAP_DONE:<code>" sentinel that xtask run-tests (cmd_run_tests.rs) waits on.
 * tf_tap_finish() emits the plan + pass/fail summary but NOT the sentinel, so
 * this runner emits it explicitly after the summary.
 *
 * Copyright (c) 2026 The agentOS Project
 * SPDX-License-Identifier: BSD-2-Clause
 */

#include "test_framework.h"
#include "../../kernel/agentos-root-task/include/agentos.h"

/* ── Contract suites under test ──────────────────────────────────────────────
 *
 * test_framework.h keeps its pass/fail counters in file-`static` storage, so
 * the suites MUST share a single translation unit with this runner for the
 * TAP plan/summary to aggregate.  We therefore #include the suite .c bodies
 * directly (a unity build) rather than link them as separate objects.  Each
 * suite's "" includes resolve relative to its own directory (tests/contracts),
 * and test_framework.h / agentos.h are #pragma once / guarded.
 *
 * Scope: only PDs that actually speak seL4 IPC on their listen endpoint and
 * are present in a GUEST_OS=none test image — EventBus, serial_pd, log_drain.
 * Excluded for now (tracked in agentos-8f5 / agentos-0h4):
 *   - cc_pd: its protocol runs over virtio-serial, not a seL4 endpoint, so a
 *     microkit_ppcall() to it would block; needs a virtio-serial test driver.
 *   - guest lifecycle: no guest VMM PD exists under GUEST_OS=none; needs a
 *     guest-enabled test image.
 */
#include "../contracts/eventbus_test.c"
#include "../contracts/log_drain_test.c"
#include "../../kernel/agentos-root-task/include/serial_log.h"

/* ── libmicrokit symbol shim (agentos-8f5) ───────────────────────────────────
 *
 * agentOS PDs do not link libmicrokit, and the release kernel disables
 * CONFIG_PRINTING (seL4_DebugPutChar is a no-op).  Two consequences:
 *  1. microkit.h's inline helpers reference a handful of libmicrokit externs
 *     (microkit_dbg_puts/_put32, microkit_name, microkit_pps) — we define them.
 *  2. test_framework emits via microkit_dbg_puts; route it through serial_pd's
 *     formal contract and the shared transfer page.
 *
 * microkit_pps is the bitmask of valid protected-procedure channels; if a
 * channel's bit is clear, microkit_ppcall() takes its invalid-channel branch
 * and never issues the seL4_Call.  We set all bits so every ppcall goes out.
 */
char      microkit_name[MICROKIT_PD_NAME_LENGTH] = "test_runner";
seL4_Word microkit_pps = ~(seL4_Word)0;           /* all channels valid */

#define TEST_RUNNER_SERIAL_EP ((seL4_CPtr)(74u + CH_SERIAL_PD))
static serial_log_t g_test_log = {
    .ep = TEST_RUNNER_SERIAL_EP,
};

void microkit_dbg_putc(int c) { serial_log_putc(&g_test_log, (char)c); }
/* TAP builds a line from several calls. Flush on newline or buffer limit
 * so concurrent diagnostics cannot splice between fields of a short line. */
void microkit_dbg_puts(const char *s)
{
    for (; s && *s; ++s) microkit_dbg_putc(*s);
}
void microkit_dbg_put32(seL4_Uint32 x)
{
    char buf[11];
    int  i = 10;
    buf[i] = '\0';
    if (x == 0u) { microkit_dbg_putc('0'); return; }
    while (x > 0u && i > 0) { buf[--i] = (char)('0' + (x % 10u)); x /= 10u; }
    microkit_dbg_puts(&buf[i]);
}

/* The PL011 mux requires a full raw IPC frame. The legacy host suite's
 * short MR calls are invalid here. Keep test traffic off the TAP log slot. */
static sel4_msg_t serial_probe(uint32_t opcode, uint32_t size, uint32_t slot,
                               uint32_t value)
{
    sel4_msg_t req = {0}, rep = {0};
    req.opcode = opcode;
    req.length = size;
    serial_log_wr32(req.data, 0, slot);
    serial_log_wr32(req.data, 4, value);
    sel4_call(TEST_RUNNER_SERIAL_EP, &req, &rep);
    return rep;
}

static int serial_success(const sel4_msg_t *rep, uint32_t size)
{
    return rep->opcode == SEL4_ERR_OK && rep->length == size &&
           serial_log_rd32(rep->data, 0) == SERIAL_OK;
}

static void serial_check(int ok, const char *name)
{
    if (ok) _tf_ok(name);
    else _tf_fail_point(name, "unexpected serial reply");
}

static int serial_rate(uint32_t slot, uint32_t expected)
{
    sel4_msg_t rep = serial_probe(MSG_SERIAL_STATUS, sizeof(struct serial_req_status), slot, 0);
    return serial_success(&rep, sizeof(struct serial_reply_status)) &&
           serial_log_rd32(rep.data, 4) == expected;
}

static void run_target_serial_tests(void)
{
    TEST_SECTION("serial_pd");
    sel4_msg_t rep = serial_probe(MSG_SERIAL_OPEN, sizeof(struct serial_req_open), 0, 0);
    uint32_t slot = serial_log_rd32(rep.data, 4);
    int opened = serial_success(&rep, sizeof(struct serial_reply_open)) &&
                 slot < SERIAL_MAX_CLIENTS && slot != g_test_log.slot;
    serial_check(opened, "serial_pd: OPEN independent slot");
    if (!opened) return;

    rep = serial_probe(MSG_SERIAL_CONFIGURE, sizeof(struct serial_req_configure), slot, 115200);
    serial_check(serial_success(&rep, sizeof(struct serial_reply_configure)),
                 "serial_pd: CONFIGURE 115200");

    rep = serial_probe(MSG_SERIAL_WRITE, sizeof(struct serial_req_write) - 1, slot, 1);
    serial_check(rep.opcode == SEL4_ERR_BAD_ARG && rep.length == 0,
                 "serial_pd: reject truncated WRITE");

    static const char line[] = "# serial-slot-probe\n";
    volatile uint8_t *page = (volatile uint8_t *)AGENTOS_SERIAL_SHMEM_VA;
    for (uint32_t i = 0; i < sizeof(line) - 1; ++i)
        page[SERIAL_SHMEM_SLOT_OFFSET(slot) + i] = (uint8_t)line[i];
    rep = serial_probe(MSG_SERIAL_WRITE, sizeof(struct serial_req_write), slot, sizeof(line) - 1);
    serial_check(serial_success(&rep, sizeof(struct serial_reply_write)) &&
                 serial_log_rd32(rep.data, 4) == sizeof(line) - 1,
                 "serial_pd: WRITE shared slot");

    rep = serial_probe(MSG_SERIAL_READ, sizeof(struct serial_req_read), slot, 0);
    serial_check(serial_success(&rep, sizeof(struct serial_reply_read)) &&
                 serial_log_rd32(rep.data, 4) == 0, "serial_pd: READ zero limit");

    rep = serial_probe(MSG_SERIAL_STATUS, sizeof(struct serial_req_status), slot, 0);
    serial_check(serial_success(&rep, sizeof(struct serial_reply_status)) &&
                 serial_log_rd32(rep.data, 4) == 115200 &&
                 serial_log_rd32(rep.data, 12) == sizeof(line) - 1,
                 "serial_pd: STATUS exact transmit count");

    rep = serial_probe(MSG_SERIAL_CLOSE, sizeof(struct serial_req_close), slot, 0);
    serial_check(serial_success(&rep, sizeof(struct serial_reply_close)),
                 "serial_pd: CLOSE");
    rep = serial_probe(MSG_SERIAL_STATUS, sizeof(struct serial_req_status), slot, 0);
    serial_check(rep.opcode == SEL4_ERR_BAD_ARG && rep.length == 4 &&
                 serial_log_rd32(rep.data, 0) == SERIAL_ERR_BAD_SLOT,
                 "serial_pd: reject closed slot");

    /* The TAP writer remains open throughout. Restore its line rate
     * before printing any result, including a failed observation. */
    rep = serial_probe(MSG_SERIAL_CONFIGURE, sizeof(struct serial_req_configure),
                       g_test_log.slot, 38400);
    int changed = serial_success(&rep, sizeof(struct serial_reply_configure)) &&
                  serial_rate(g_test_log.slot, 38400);
    rep = serial_probe(MSG_SERIAL_OPEN, sizeof(struct serial_req_open), 0, 0);
    slot = serial_log_rd32(rep.data, 4);
    opened = serial_success(&rep, sizeof(struct serial_reply_open)) &&
             slot < SERIAL_MAX_CLIENTS && slot != g_test_log.slot;
    int inherited = opened && serial_rate(slot, 38400);
    rep = serial_probe(MSG_SERIAL_CONFIGURE, sizeof(struct serial_req_configure),
                       g_test_log.slot, 115200);
    int restored = serial_success(&rep, sizeof(struct serial_reply_configure)) &&
                   serial_rate(g_test_log.slot, 115200) && opened && serial_rate(slot, 115200);
    if (opened) {
        rep = serial_probe(MSG_SERIAL_CLOSE, sizeof(struct serial_req_close), slot, 0);
        restored = restored && serial_success(&rep, sizeof(struct serial_reply_close));
    }
    serial_check(changed && inherited, "serial_pd: reopened slot sees 38400");
    serial_check(restored, "serial_pd: shared rate restored to 115200");
}

/* ── Emit the run-tests sentinel ──────────────────────────────────────────── */
/*
 * tf_tap_finish() prints "1..N", "# passed", "# failed" but intentionally does
 * NOT print the TAP_DONE sentinel (it is shared with the simulator harness,
 * which has its own completion path).  cmd_run_tests.rs::parse_tap_done() keys
 * off "TAP_DONE:<code>" with code 0 == pass, so derive the code from the
 * framework's running fail counter.
 */
static inline void target_tap_done(void)
{
    _tf_puts("TAP_DONE:");
    _tf_put_uint((uint64_t)(_tf_fail > 0 ? 1 : 0));
    _tf_puts("\n");
}

/* ── Entry point ──────────────────────────────────────────────────────────── */
/*
 * Run the core contract suites against real channels, then emit the summary
 * and the sentinel.  Channels come from agentos.h and match the controller's
 * view of each PD endpoint.
 */
void target_contract_runner_main(void)
{
    tf_tap_init("agentOS-target-contracts");

    run_eventbus_tests((microkit_channel)MONITOR_CH_EVENTBUS);
    run_target_serial_tests();
    run_log_drain_tests((microkit_channel)CH_LOG_DRAIN);
    _tf_puts("# skip: cc_pd (virtio-serial protocol) + guest (no VMM under GUEST_OS=none)\n");

    tf_tap_finish();
    target_tap_done();
}

/* ── PD entry point ──────────────────────────────────────────────────────────
 *
 * pd_entry.c calls pd_main(my_ep, ns_ep).  The runner is a pure client: it
 * issues PPCs to the service PDs and needs neither its own server endpoint nor
 * the nameserver.  After emitting TAP_DONE (which the run-tests harness waits
 * on, then tears down QEMU) it parks.
 */
void pd_main(seL4_CPtr my_ep, seL4_CPtr ns_ep)
{
    (void)my_ep;
    (void)ns_ep;
    target_contract_runner_main();
    for (;;) {
        seL4_Yield();
    }
}
