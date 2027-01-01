/* Real log encoder -> real serial dispatcher -> captured UART bytes. */
#include <assert.h>
#include <pthread.h>
#include <sched.h>
#include <stdio.h>
#include <platform/log_ring.h>
#include "log_serial_driver.h"

#ifdef TEST_CONFIGURED_RINGS
#define AGENTOS_LOG_RINGS
static aos_log_config_t fixture = {
    .count = 2, .clients = {{.name = "alpha"}, {.name = "beta"}}
};
#undef AOS_LOG_CONFIG_VA
#define AOS_LOG_CONFIG_VA ((uintptr_t)&fixture)
#endif

#define LOG_DRAIN_TEST_CALL log_serial_call
#include "../../services/log-drain/log_drain.c"

static uint8_t pages[2][4096];
#define shared pages[1]
static uint8_t rings[MAX_LOG_RINGS * RING_SIZE];
/* A drain can tag up to 254 short lines in a single snapshot. */
static char output[3 * AOS_LOG_PAGE];
static size_t output_len;
static unsigned write_calls;
static bool truncate_ack;
static unsigned drop_ack_at;
#if defined(TEST_COLLECTOR_PAIR) && !defined(TEST_CONFIGURED_RINGS)
static unsigned bad_pair_ack;
#endif
static size_t stall_after;
static bool stall_active;

void log_serial_capture(char c)
{
    assert(output_len < sizeof(output));
    output[output_len++] = c;
    if (stall_active && output_len == stall_after) log_serial_driver_full(1);
}

void log_serial_call(seL4_CPtr ep, const sel4_msg_t *req, sel4_msg_t *rep)
{
    assert(ep == 1);
    if (req->opcode == MSG_SERIAL_OPEN) {
        assert(req->length == 4);
        assert(data_rd32(req->data, 0) == 0);
    } else {
        assert(req->opcode == MSG_SERIAL_WRITE);
        assert(req->length == 8);
        assert(data_rd32(req->data, 4) <= SERIAL_COLLECTOR_WRITE_BYTES);
        write_calls++;
    }
    size_t before = output_len;
    rep->opcode = log_serial_driver_call(req->opcode, req->length, req->data,
                                        &rep->length, rep->data);
    if (stall_active && req->opcode == MSG_SERIAL_WRITE &&
        output_len - before < data_rd32(req->data, 4))
        log_serial_driver_check_busy(rep->opcode, rep->length, rep->data, output_len - before);
    if (req->opcode == MSG_SERIAL_WRITE &&
        (truncate_ack || (drop_ack_at && write_calls == drop_ack_at))) rep->length = 4;
#if defined(TEST_COLLECTOR_PAIR) && !defined(TEST_CONFIGURED_RINGS)
    /* The host UART sink already accepted the WRITE. Challenge only the reply. */
    if (bad_pair_ack && req->opcode == MSG_SERIAL_WRITE) {
        uint32_t n = data_rd32(req->data, 4);
        assert(rep->opcode == SEL4_ERR_OK && rep->length == 8 &&
               data_rd32(rep->data, 4) == n && n > 1);
        enum { BUSY = 6, UNAVAILABLE = 6 }; /* Standalone host codec. */
        switch (bad_pair_ack) {
        case 1: rep->length = 4; break;
        case 2: data_wr32(rep->data, 4, n - 1); break;
        case 3: rep->opcode = BUSY; data_wr32(rep->data, 4, n - 1); break;
        case 4: rep->opcode = BUSY; data_wr32(rep->data, 0, UNAVAILABLE); break;
        case 5: rep->opcode = BUSY; data_wr32(rep->data, 0, UNAVAILABLE);
                data_wr32(rep->data, 4, n + 1); break;
        default: assert(0);
        }
    }
#endif
}

static void setup(void)
{
    memset(shared, 0xA5, sizeof(shared));
    memset(rings, 0, sizeof(rings));
    output_len = 0;
    write_calls = 0;
    log_serial_driver_init(pages[0]);
    log_drain_rings_vaddr = (uintptr_t)rings;
    serial_shmem_vaddr = (uintptr_t)shared;
    log_drain_test_init();
    g_serial_ep = 1;
}

#ifdef AGENTOS_LOG_RINGS
static void expect_output(const char *text)
{
    assert(output_len == strlen(text) && !memcmp(output, text, output_len));
    output_len = 0;
}

/* Acquire before, between or after the two releases. Even across wrap,
 * the first turn must stop at the original snapshot boundary. */
static void check_pair_snapshot(unsigned visible)
{
    static aos_log_ring_t source;
    static const char direct[] = "peer 001 status ok\n";
    static const char batch[] = "batch 001 "
                                "AAAAAAAAAAAAAAAD" "AAAAAAAAAAAAAAAD"
                                "AAAAAAAAAAAAAAAD" "AAAAAAAAAAAAAAAD\n";
    static const char tag[] = "\033[36m[alpha]\033[0m ";
    _Static_assert(sizeof(direct) == 20 && sizeof(batch) == 76, "trace widths");
    char expected[160];
    int length = snprintf(expected, sizeof(expected), "%s%s%s%s", tag, direct, tag, batch);
    assert(length > 0 && (size_t)length < sizeof(expected));
    unsigned bytes = visible == 2 ? 94 : visible == 1 ? 19 : 0;
    size_t prefix = bytes + visible * (sizeof(tag) - 1);
    setup();
    try_serial_init();
    assert(serial_ready);
    source.magic = AOS_LOG_MAGIC;
    log_drain_rings_vaddr = (uintptr_t)&source;
    log_ring_state_t *rs = get_or_create_ring_state(0, 0);
    assert(rs);
    for (unsigned start = 0; start < AOS_LOG_DATA; ++start) {
        source.head = source.tail = start;
#if defined(TEST_LABEL_STOCK) || defined(TEST_LABEL_TRIAL)
        label_calls = 0;
#endif
        write_calls = 0;
        uint64_t before = rs->bytes_total;
        drain_cursor_t cursor;
        if (!visible) assert(begin_drain(0, rs, &cursor));
#ifdef TEST_PAIR_SPACE
        uint32_t token;
        assert(start_pair(&source, direct, &token));
#else
        assert(aos_log_ring_append(&source, direct, 19) == 19);
#endif
        if (visible == 1) assert(begin_drain(0, rs, &cursor));
#ifdef TEST_PAIR_SPACE
#ifdef TEST_PAIR_SPAN
        char pending[sizeof(batch)] = "batch 001 ";
        pending[BATCH_BYTES - 1] = '\n';
        char *out = decision_span(&source, pending, token);
        for (unsigned i = 0; i <= DECISIONS; ++i) {
            // A reader can wake on a different producer while this batch
            // is unfinished, even after all decisions have been written.
            if (visible == 1) {
                if (i) assert(begin_drain(0, rs, &cursor));
                assert(!drain_turn(0, rs, &cursor));
                assert(cursor.drained == (i ? 0u : DIRECT_BYTES));
                assert(source.tail == (start + DIRECT_BYTES) % AOS_LOG_DATA);
                assert(output_len == prefix && !memcmp(output, expected, prefix));
                assert(write_calls == 1 && !rs->line_pos && !unconfirmed);
            }
            if (i < DECISIONS) out[i] = batch[HEADER_BYTES + i];
        }
        assert(publish_span(&source, pending, token));
        if (visible == 1) {
            drain_all();
            assert(source.head == (start + PAIR_BYTES) % AOS_LOG_DATA);
            assert(source.head == source.tail && !source.lost_writes);
            assert(write_calls == 2 && rs->bytes_total == before + PAIR_BYTES);
            expect_output(expected);
            continue;
        }
#else
        assert(finish_pair(&source, batch, token));
#endif
#else
        assert(aos_log_ring_append(&source, batch, 75) == 75);
#endif
        assert(source.tail == start && source.head == (start + 94) % AOS_LOG_DATA);
        if (visible == 2) assert(begin_drain(0, rs, &cursor));
        assert(cursor.head == (start + bytes) % AOS_LOG_DATA && cursor.tail == start);
        assert(!drain_turn(0, rs, &cursor));
        assert(source.tail == (start + bytes) % AOS_LOG_DATA && cursor.drained == bytes);
        assert(output_len == prefix && !memcmp(output, expected, prefix));
        drain_all();
        assert(source.head == source.tail && !source.lost_writes);
#ifdef TEST_COLLECTOR_PAIR
        assert(write_calls == (visible == 1 ? 2 : 1));
#else
        assert(write_calls == 2);
#endif
        assert(rs->bytes_total == before + 94 && !rs->line_pos && !unconfirmed);
#if defined(TEST_LABEL_STOCK)
        assert(label_calls == 2);
#elif defined(TEST_LABEL_TRIAL)
        assert(label_calls == (visible == 1 ? 2u : 1u));
#endif
        expect_output(expected);
    }
}

// A confirmed prefix cannot survive another producer's turn. Even when
// no other producer is ready the transfer slot may have been reused.
// Lose one acknowledgement at each WRITE of the first turn. The
// UART has already accepted the bytes, so none may be replayed.
static void check_turn_boundary(void)
{
    static aos_log_ring_t source;
    static const char lines[] = "1\n2\n3\n4\n5\n";
    const char tag[] = "\033[36m[alpha]\033[0m ";
#ifdef TEST_COLLECTOR_PAIR
    // The archived lookahead collector acknowledges pairs in this turn.
    // An ambiguous first pair forces record three down the private path.
    const unsigned group = 2;
    const unsigned writes[] = {3, 5, 4};
    const char loss[] = "\n[log_drain] unconfirmed serial messages=0x00000002\n";
#else
    const unsigned group = 1;
    const unsigned writes[] = {5, 6, 6, 6, 6};
    const char loss[] = "\n[log_drain] unconfirmed serial messages=0x00000001\n";
#endif
    for (unsigned missing = 0; missing <= RECORDS_PER_TURN / group; ++missing) {
        setup();
        try_serial_init();
        assert(serial_ready && RECORDS_PER_TURN == 4);
        log_drain_rings_vaddr = (uintptr_t)&source;
        log_ring_state_t *rs = get_or_create_ring_state(0, 0);
        assert(rs);
        source.magic = AOS_LOG_MAGIC;
        source.head = source.tail = AOS_LOG_DATA - 3;
        assert(aos_log_ring_append(&source, lines, sizeof(lines) - 1) == sizeof(lines) - 1);
        drop_ack_at = missing;
        drain_cursor_t cursor;
        assert(begin_drain(0, rs, &cursor));
        assert(drain_turn(0, rs, &cursor));
        assert(cursor.drained == 8 && source.tail == AOS_LOG_DATA - 3);
        memset(uart_tx_slot(), '!', SERIAL_COLLECTOR_WRITE_BYTES);
        assert(!drain_turn(0, rs, &cursor));
        drop_ack_at = 0;
        assert(!unconfirmed && source.tail == source.head);
        assert(write_calls == writes[missing]);
        char expected[256];
        size_t used = 0;
        for (unsigned record = 1; record <= 5; ++record) {
            int n = snprintf(expected + used, sizeof(expected) - used, "%s%s%u\n",
                missing && record == group * missing + 1 ? loss : "", tag, record);
            assert(n > 0 && (size_t)n < sizeof(expected) - used);
            used += n;
        }
        expect_output(expected);
    }
    puts("PASS: turn boundary slot reuse and each missing acknowledgement");
}

// Model independent root configurations, with nonzero padding after
// each terminator. A shorter name must not retain its predecessor's bytes.
static void check_configured_tags(aos_log_ring_t *a, aos_log_ring_t *b)
{
    char text[256];
    const unsigned width = sizeof(fixture.clients[0].name);
    for (unsigned len = 0; len < width; ++len) {
        char *left = fixture.clients[0].name, *right = fixture.clients[1].name;
        memset(left, 'a', width);
        memset(right, 'Z', width);
        left[len] = 0;
        right[width - 1 - len] = 0;
        setup();
        try_serial_init();
        log_drain_rings_vaddr = (uintptr_t)a;
        a->lost_writes = 0;
        assert(serial_ready && get_or_create_ring_state(0, 0));
        assert(get_or_create_ring_state(1, 1));
        for (unsigned start = 0; start < AOS_LOG_DATA; start++) {
            a->head = a->tail = start;
            b->head = b->tail = AOS_LOG_DATA - 1 - start;
            ++a->lost_writes;
            assert(aos_log_ring_append(a, "ok\n", 3) == 3);
            assert(aos_log_ring_append(b, "no\n", 3) == 3);
            write_calls = 0;
            drain_all();
            int n = snprintf(text, sizeof(text),
                "\033[36m[%s]\033[0m producer reports incomplete writes=0x%08x\n"
                "\033[36m[%s]\033[0m ok\n\033[36m[%s]\033[0m no\n",
                left, a->lost_writes, left, right);
            assert(n > 0 && (size_t)n < sizeof(text));
            expect_output(text);
            assert(write_calls == 3 && a->head == a->tail && b->head == b->tail);
        }
    }
    puts("PASS: adjacent producer tags and loss at all name lengths and ring offsets");
}

int main(void)
{
    setup();
    try_serial_init();
    assert(serial_ready);
    static aos_log_ring_t sources[2];
    log_drain_rings_vaddr = (uintptr_t)sources;
    for (unsigned i = 0; i < 2; ++i) {
        sources[i].magic = AOS_LOG_MAGIC;
        assert(get_or_create_ring_state(i, i));
    }
    for (unsigned op = OP_LOG_STATUS; op <= OP_LOG_WRITE; ++op) {
        sel4_msg_t req = {.opcode = op, .length = op == OP_LOG_STATUS ? 0 : 8};
        sel4_msg_t rep = {.length = 8};
        assert(log_drain_dispatch_one(1, &req, &rep) == SEL4_ERR_INVALID_OP);
        assert(!rep.length && ring_count == 2);
    }
    aos_log_ring_t *a = &sources[0], *b = &sources[1];
    a->head = a->tail = AOS_LOG_DATA - 2;
    assert(aos_log_ring_append(a, "partial", 7) == 7);
    assert(aos_log_ring_append(b, "kept", 4) == 4);
    drain_all();
    drain_all();
    assert(a->tail == 5 && b->tail == 4);
    expect_output("");
    // A loss notice may arrive with no new payload. Discard only A's fragment.
    a->lost_writes = UINT32_MAX;
    drain_all();
    drain_all();
    expect_output("\033[36m[alpha]\033[0m producer reports incomplete writes=0xffffffff\n");
    assert(aos_log_ring_append(a, "after\n", 6) == 6);
    drain_all();
    expect_output("\033[36m[alpha]\033[0m after\n");
    assert(aos_log_ring_append(b, " line\n", 6) == 6);
    a->head = AOS_LOG_DATA;
    assert(!aos_log_ring_append(a, "bad", 3) && !a->lost_writes);
    drain_all();
    drain_all();
    expect_output("\033[36m[alpha]\033[0m producer reports incomplete writes=0x00000000\n"
                  "\033[36m[beta]\033[0m kept line\n");
    assert(a->tail == 11 && b->tail == 10);
    a->head = a->tail;
    assert(aos_log_ring_append(a, "fresh\n", 6) == 6);
    drain_all();
    expect_output("\033[36m[alpha]\033[0m fresh\n");
    assert(a->tail == 17 && total_bytes == 29 && !unconfirmed);
    puts("PASS: empty loss, counter wrap, malformed cursor, private fragments and authority");
    check_turn_boundary();
    for (unsigned visible = 0; visible <= 2; ++visible) check_pair_snapshot(visible);
    puts("PASS: collector snapshot before, between and after releases at all offsets");
    check_configured_tags(a, b);
    return 0;
}
#else
static void append_ring(unsigned slot, const char *text)
{
    ld_ring_header_t *hdr = (ld_ring_header_t *)(rings + slot * RING_SIZE);
    hdr->magic = LOG_RING_MAGIC;
    while (*text) {
        rings[slot * RING_SIZE + RING_HEADER_SIZE + hdr->head] = (uint8_t)*text++;
        hdr->head = (hdr->head + 1) % RING_BUF_SIZE;
    }
}

static uint32_t flush_ring(unsigned slot, unsigned id)
{
    sel4_msg_t req = {0}, rep = {0};
    req.opcode = OP_LOG_WRITE;
    req.length = 8;
    data_wr32(req.data, 0, slot);
    data_wr32(req.data, 4, id);
    return log_drain_dispatch_one(0, &req, &rep);
}

/* Both lines fit the local line buffer. Together they straddle every
 * possible serial write boundary. Verify the bytes, not a call count. */
static void check_line_pairs(void)
{
    static const char tag[] = "\033[36m[log_drain]\033[0m ";
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    assert(serial_ready && serial_slot == 1);
    ld_ring_header_t *hdr = (ld_ring_header_t *)rings;
    for (unsigned a = 0; a < 255; ++a) {
        for (unsigned b = 0; b < 255; ++b) {
            char line[256], expected[640];
            size_t used = 0;
            output_len = 0;
            write_calls = 0;
            for (unsigned i = 0; i < 2; ++i) {
                unsigned n = i ? b : a;
                memset(line, i ? 'b' : 'a', n);
                line[n] = '\n';
                line[n + 1] = 0;
                append_ring(0, line);
                memcpy(expected + used, tag, sizeof(tag) - 1);
                used += sizeof(tag) - 1;
                memcpy(expected + used, line, n + 1);
                used += n + 1;
            }
            assert(flush_ring(0, 13) == SEL4_ERR_OK);
            assert(hdr->tail == hdr->head && !unconfirmed);
            assert(output_len == used && !memcmp(output, expected, used));
            assert(write_calls == 2);
        }
    }
    for (size_t i = 0; i < sizeof(shared); ++i)
        if (i < SERIAL_SHMEM_SLOT_STRIDE ||
            i >= SERIAL_SHMEM_SLOT_STRIDE + SERIAL_COLLECTOR_WRITE_BYTES)
            assert(shared[i] == 0xA5);
    puts("PASS: 65025 adjacent line lengths, wrapped cursors and nonzero TX slot bounds");
}

/* The direct and batch records share a wake. A full UART in either
 * record must leave the same delivered prefix and exact loss count. */
static void check_pair_backpressure(void)
{
#define PAIR_TAG "\033[36m[log_drain]\033[0m "
#define DECISIONS "AAAAAAAAAAAAAAAD"
#define DIRECT "peer 001 status ok\n"
#define BATCH "batch 001 " DECISIONS DECISIONS DECISIONS DECISIONS "\n"
    const char pair[] = PAIR_TAG DIRECT PAIR_TAG BATCH;
    const size_t split = sizeof(PAIR_TAG DIRECT) - 1;
#ifdef TEST_COLLECTOR_PAIR
    for (unsigned fault = 1; fault <= 5; ++fault) {
        setup();
        try_serial_init();
        append_ring(0, DIRECT BATCH);
        bad_pair_ack = fault;
        assert(flush_ring(0, 13) == SEL4_ERR_OK);
        bad_pair_ack = 0;
        assert(write_calls == 1 && unconfirmed == 2);
        assert(output_len == sizeof(pair)-1 && !memcmp(output, pair, output_len));
        append_ring(0, "next\n");
        assert(flush_ring(0, 13) == SEL4_ERR_OK);
        static const char suffix[] =
            "\n[log_drain] unconfirmed serial messages=0x00000002\n" PAIR_TAG "next\n";
        assert(write_calls == 3 && !unconfirmed);
        assert(output_len == sizeof(pair) + sizeof(suffix) - 2);
        assert(!memcmp(output, pair, sizeof(pair)-1));
        assert(!memcmp(output + sizeof(pair)-1, suffix, sizeof(suffix)-1));
    }
    puts("PASS: five malformed paired WRITE replies, both records uncertain, no replay");
#endif
    for (size_t cut = 0; cut < sizeof(pair) - 1; ++cut) {
        setup();
        try_serial_init();
        assert(serial_ready);
        ld_ring_header_t *hdr = (ld_ring_header_t *)rings;
        hdr->tail = hdr->head = RING_BUF_SIZE - 1 - cut;
        append_ring(0, DIRECT BATCH);
        stall_after = cut;
        stall_active = true;
        log_serial_driver_full(cut == 0);
        assert(flush_ring(0, 13) == SEL4_ERR_OK);
        assert(hdr->head == hdr->tail && output_len == cut);
        assert(!memcmp(output, pair, cut));
        unsigned lost = cut < split ? 2 : 1;
        assert(unconfirmed == lost);
        stall_active = false;
        log_serial_driver_full(0);
        append_ring(0, "next\n");
        assert(flush_ring(0, 13) == SEL4_ERR_OK && !unconfirmed);
        char suffix[128];
        int n = snprintf(suffix, sizeof(suffix),
            "\n[log_drain] unconfirmed serial messages=0x%08x\n" PAIR_TAG "next\n", lost);
        assert(n > 0 && (size_t)n < sizeof(suffix) && output_len == cut + (size_t)n);
        assert(!memcmp(output + cut, suffix, (size_t)n));
    }
#undef BATCH
#undef DIRECT
#undef DECISIONS
#undef PAIR_TAG
    puts("PASS: exact paired trace loss across every UART stall boundary");
}

static void check_tagged_receipts(void)
{
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    assert(serial_ready && serial_slot == 1);
    char name[52], line[256], expected[SERIAL_COLLECTOR_WRITE_BYTES + 1];
    memset(name, 'n', sizeof(name) - 1);
    name[sizeof(name) - 1] = 0;
    memset(line, 'a', sizeof(line) - 1);
    line[sizeof(line) - 1] = 0;
    int n = snprintf(expected, sizeof(expected), "\033[36m[%s]\033[0m %s\n", name, line);
    assert(n == SERIAL_COLLECTOR_WRITE_BYTES);
    uart_tagged_line(name, line);
    assert(write_calls == 1 && output_len == (size_t)n);
    assert(!memcmp(output, expected, output_len));
    for (size_t i = 0; i < sizeof(shared); ++i) {
        size_t offset = SERIAL_SHMEM_SLOT_OFFSET(1);
        if (i < offset || i >= offset + output_len) assert(shared[i] == 0xA5);
    }

    output_len = 0;
    truncate_ack = true;
    uart_tagged_line("t", "once");
    assert(unconfirmed == 1 && write_calls == 2);
    uart_tagged_line("t", "withheld");
    assert(unconfirmed == 2 && write_calls == 3);
    truncate_ack = false;
    uart_tagged_line("t", "back");
    uart_tagged_line("t", "next");
    const char recovered[] =
        "\033[36m[t]\033[0m once\n"
        "\n[log_drain] unconfirmed serial messages=0x00000001\n"
        "\n[log_drain] unconfirmed serial messages=0x00000002\n"
        "\033[36m[t]\033[0m back\n"
        "\033[36m[t]\033[0m next\n";
    assert(!unconfirmed && write_calls == 6);
    assert(output_len == sizeof(recovered) - 1 && !memcmp(output, recovered, output_len));
    puts("PASS: maximum tagged transfer, slot guards and ambiguous tagged receipt recovery");

    /* Stall the data register at every possible prefix. The real driver
     * must return BUSY with that count. A second message cannot pass a
     * stalled loss notice. After recovery neither message may be replayed. */
    static const char suffix[] =
        "\n[log_drain] unconfirmed serial messages=0x00000002\n"
        "\033[36m[t]\033[0m recovered\n";
    for (size_t cut = 0; cut < (size_t)n; ++cut) {
        output_len = write_calls = 0;
        stall_after = cut;
        stall_active = true;
        log_serial_driver_full(cut == 0);
        uart_tagged_line(name, line);
        assert(write_calls == 1 && unconfirmed == 1 && output_len == cut);
        uart_tagged_line("t", "withheld");
        assert(write_calls == 2 && unconfirmed == 2 && output_len == cut);
        log_serial_driver_full(0);
        stall_active = false;
        stall_after = 0;
        uart_tagged_line("t", "recovered");
        assert(write_calls == 4 && unconfirmed == 0);
        assert(output_len == cut + sizeof(suffix) - 1);
        assert(!memcmp(output, expected, cut));
        assert(!memcmp(output + cut, suffix, sizeof(suffix) - 1));
    }
    puts("PASS: every tagged UART stall prefix, blocked notice and recovery without replay");
}

/* A writer can forge both shared cursors while the collector serves a
 * different ring. A pending turn must resume from its private snapshot. */
static void check_snapshot_wrap(void)
{
    static const char payload[] = "a\nb\nc\nd\ne\n";
#define TAGGED(s) "\033[36m[log_drain]\033[0m " s "\n"
    static const char expected[] =
        TAGGED("a") TAGGED("b") TAGGED("c") TAGGED("d") TAGGED("e");
#undef TAGGED
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    log_ring_state_t *rs = get_or_create_ring_state(13, 0);
    assert(rs && serial_ready);
    ld_ring_header_t *hdr = (ld_ring_header_t *)rings;
    for (uint32_t start = 0; start < RING_BUF_SIZE; ++start) {
        output_len = 0;
        hdr->head = hdr->tail = start;
        append_ring(0, payload);
        uint32_t end = hdr->head;
        drain_cursor_t cursor;
        assert(begin_drain(0, rs, &cursor));
        assert(drain_turn(0, rs, &cursor));
        assert(cursor.drained == 8 && hdr->tail == start);
        hdr->head = UINT32_MAX;
        hdr->tail = RING_BUF_SIZE;
        assert(!drain_turn(0, rs, &cursor));
        assert(cursor.drained == sizeof(payload) - 1 && hdr->tail == end);
        assert(output_len == sizeof(expected) - 1);
        assert(!memcmp(output, expected, output_len));
        assert(!begin_drain(0, rs, &cursor));
    }
    puts("PASS: private drain cursor at every ring offset across hostile header changes");
}

/* Cross every private fragment boundary with every ring wrap in a
 * maximum-size line. Three following records fill the rest
 * of the turn when the delimiter arrives in the second snapshot. */
static void check_fragment_wrap(void)
{
    static const char tag[] = "\033[36m[log_drain]\033[0m ";
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    log_ring_state_t *rs = get_or_create_ring_state(13, 0);
    assert(rs && serial_ready);
    ld_ring_header_t *hdr = (ld_ring_header_t *)rings;
    char payload[254], expected[512];
    size_t used = 0;
    for (unsigned i = 0; i < sizeof(payload); ++i)
        payload[i] = i % 7 ? 'a' + i % 26 : 127;
    memcpy(expected, tag, sizeof(tag) - 1);
    used += sizeof(tag) - 1;
    for (unsigned i = 0; i < sizeof(payload); ++i)
        expected[used++] = payload[i] == 127 ? '?' : payload[i];
    expected[used++] = '\n';
    for (unsigned i = 0; i < 4; ++i) {
        memcpy(expected + used, tag, sizeof(tag) - 1);
        used += sizeof(tag) - 1;
        expected[used++] = '0' + i;
        expected[used++] = '\n';
    }
    hdr->magic = LOG_RING_MAGIC;
    for (uint32_t split = 1; split <= sizeof(payload); ++split) {
        for (uint32_t wrap = 1; wrap <= sizeof(payload) + 1; ++wrap) {
            output_len = write_calls = 0;
            hdr->head = hdr->tail = RING_BUF_SIZE - wrap;
            uint64_t before = rs->bytes_total;
            for (unsigned i = 0; i < sizeof(payload); ++i) {
                rings[RING_HEADER_SIZE + hdr->head] = payload[i];
                hdr->head = (hdr->head + 1) % RING_BUF_SIZE;
                if (i + 1 == split) {
                    assert(drain_ring(0, rs) == split && rs->line_pos == split);
                    assert(hdr->head == hdr->tail && !write_calls && !output_len);
                }
            }
            append_ring(0, "\n0\n1\n2\n3\n");
            uint32_t prior = hdr->tail;
            drain_cursor_t cursor;
            assert(begin_drain(0, rs, &cursor));
            assert(drain_turn(0, rs, &cursor));
            assert(write_calls == 4 && hdr->tail == prior && cursor.drained == 261 - split);
            assert(!drain_turn(0, rs, &cursor));
            assert(rs->bytes_total - before == 263 && cursor.drained == 263 - split);
            assert(!rs->line_pos && hdr->tail == hdr->head && !unconfirmed);
            assert(write_calls == 5 && output_len == used && !memcmp(output, expected, used));
        }
    }
    puts("PASS: 64770 maximum-line fragment and wrap pairs across collector turns");
}

/* Exercise every possible byte in every lane, including newline inside
 * a word that crosses the four-record turn boundary. */
static void check_byte_lanes(void)
{
    static const char tag[] = "\033[36m[log_drain]\033[0m ";
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    ld_ring_header_t *hdr = (ld_ring_header_t *)rings;
    for (unsigned start = 0; start < 8; ++start) {
        for (unsigned pos = 0; pos < 8; ++pos) {
            for (unsigned byte = 0; byte < 256; ++byte) {
                char data[] = "\n\n\nabcdefghIJKLMNOPqrstuvwx\n";
                data[3 + pos] = (char)byte;
                hdr->magic = LOG_RING_MAGIC;
                hdr->head = hdr->tail = RING_BUF_SIZE - 8 + start;
                char expected[256];
                size_t used = 0;
                bool prefix = true;
                write_calls = output_len = 0;
                for (unsigned i = 0; i < sizeof(data) - 1; ++i) {
                    unsigned char c = data[i];
                    rings[RING_HEADER_SIZE + hdr->head] = c;
                    hdr->head = (hdr->head + 1) % RING_BUF_SIZE;
                    if (prefix) {
                        memcpy(expected + used, tag, sizeof(tag) - 1);
                        used += sizeof(tag) - 1;
                    }
                    prefix = c == '\n';
                    expected[used++] = !prefix && (c < 32 || c == 127) ? '?' : c;
                }
                assert(flush_ring(0, 13) == SEL4_ERR_OK);
                assert(hdr->tail == hdr->head && write_calls == 4u + (byte == '\n'));
                assert(output_len == used && !memcmp(output, expected, used));
            }
        }
    }
    puts("PASS: 16384 wrapped byte and alignment cases through serial dispatch");
}

enum { RECORDS = 16384, PREFILL = 254 };
static aos_log_ring_t stream;

static unsigned record_text(unsigned id, char text[33])
{
    /* The first 253 lines and the 31-byte line fill all 4079 bytes. */
    unsigned len = id < PREFILL - 1 ? 16 : id == PREFILL - 1 ? 31 : 16 + id % 17;
    assert(snprintf(text, 33, "%0*u\n", (int)len - 1, id) == (int)len);
    return len;
}

static void *publish_records(void *unused)
{
    (void)unused;
    for (unsigned id = PREFILL; id < RECORDS; ++id) {
        char text[33];
        unsigned len = record_text(id, text);
        unsigned head = __atomic_load_n(&stream.head, __ATOMIC_RELAXED);
        for (;;) {
            unsigned tail = __atomic_load_n(&stream.tail, __ATOMIC_ACQUIRE);
            unsigned free_bytes = (tail > head ? tail : tail + AOS_LOG_DATA) - head - 1;
            /* Periodically start on an empty ring. Between these points
             * the drain may advance its cursor during any append. */
            if (free_bytes >= len && (id % 64 || head == tail)) break;
            sched_yield();
        }
        assert(aos_log_ring_append(&stream, text, len) == len);
    }
    return NULL;
}

static void check_concurrent_drain(void)
{
    static const char tag[] = "\033[36m[log_drain]\033[0m ";
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    assert(serial_ready && serial_slot == 1);
    stream.magic = AOS_LOG_MAGIC;
    log_drain_rings_vaddr = (uintptr_t)&stream;
    for (unsigned id = 0; id < PREFILL; ++id) {
        char text[33];
        unsigned len = record_text(id, text);
        assert(aos_log_ring_append(&stream, text, len) == len);
    }
    assert(stream.head == AOS_LOG_DATA - 1 && stream.tail == 0);
    assert(!aos_log_ring_append(&stream, "drop\n", 5));
    log_ring_state_t state = {.active = true, .pd_id = 13};
    pthread_t writer;
    assert(!pthread_create(&writer, NULL, publish_records, NULL));
    unsigned next = 0, bytes = 0;
    while (next < RECORDS) {
        output_len = 0;
        unsigned drained = drain_ring(0, &state);
        if (!drained) {
            sched_yield();
            continue;
        }
        size_t offset = 0;
        unsigned payload = 0;
        while (offset < output_len) {
            char text[33];
            assert(next < RECORDS);
            unsigned len = record_text(next++, text);
            assert(output_len - offset >= sizeof(tag) - 1 + len);
            assert(!memcmp(output + offset, tag, sizeof(tag) - 1));
            offset += sizeof(tag) - 1;
            assert(!memcmp(output + offset, text, len));
            offset += len;
            payload += len;
        }
        assert(payload == drained && !unconfirmed && state.line_pos == 0);
        bytes += drained;
    }
    assert(!pthread_join(writer, NULL));
    assert(stream.lost_writes == 1 && stream.tail == stream.head);
    assert(stream.head == bytes % AOS_LOG_DATA && state.bytes_total == bytes);
    puts("PASS: 16384 ordered records through concurrent drain after full-ring loss");
}

static void check_fragment_handoff(void)
{
    static const char peer[] = "\033[36m[unknown]\033[0m peer\n";
    static const char tag[] = "\033[36m[log_drain]\033[0m ";
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    assert(serial_ready && serial_slot == 1);
    for (unsigned split = 1; split < 255; ++split) {
        char body[256];
        for (unsigned i = 0; i < 254; ++i) body[i] = 'a' + i % 26;
        body[254] = '\n';
        body[255] = 0;
        output_len = write_calls = 0;
        char saved = body[split];
        body[split] = 0;
        ld_ring_header_t *hdr = (ld_ring_header_t *)rings;
        unsigned start = hdr->head;
        append_ring(0, body);
        /* The producer can bypass the string API. Exercise controls
         * on both sides of the snapshot boundary, including wrap. */
        rings[RING_HEADER_SIZE + (start + split - 1) % RING_BUF_SIZE] = 0;
        body[split - 1] = '?';
        body[split] = saved;
        assert(flush_ring(0, 13) == SEL4_ERR_OK && !write_calls);
        append_ring(1, "peer\n");
        assert(flush_ring(1, 999) == SEL4_ERR_OK && write_calls == 1);
        append_ring(0, body + split);
        if (split < 254) {
            rings[RING_HEADER_SIZE + (start + split) % RING_BUF_SIZE] =
                split % 2 ? 27 : 127;
            body[split] = '?';
        }
        assert(flush_ring(0, 13) == SEL4_ERR_OK && write_calls == 2);
        const size_t offset = sizeof(peer) - 1;
        assert(output_len == offset + sizeof(tag) - 1 + 255);
        assert(!memcmp(output, peer, offset));
        assert(!memcmp(output + offset, tag, sizeof(tag) - 1));
        assert(!memcmp(output + offset + sizeof(tag) - 1, body, 255));
    }
    output_len = write_calls = 0;
    truncate_ack = true;
    append_ring(0, "once\nheld");
    assert(flush_ring(0, 13) == SEL4_ERR_OK && unconfirmed == 1);
    truncate_ack = false;
    append_ring(0, "-back\nnext\n");
    assert(flush_ring(0, 13) == SEL4_ERR_OK && !unconfirmed);
    static const char expected[] =
        "\033[36m[log_drain]\033[0m once\n"
        "\n[log_drain] unconfirmed serial messages=0x00000001\n"
        "\033[36m[log_drain]\033[0m held-back\n"
        "\033[36m[log_drain]\033[0m next\n";
    assert(write_calls == 4 && output_len == sizeof(expected) - 1);
    assert(!memcmp(output, expected, output_len));
    puts("PASS: 254 fragment boundaries across clients and ambiguous drain receipt");
}

/* Both producers have unread bytes after each of two turn boundaries.
 * A cached tag or prefetched word must survive the other producer using
 * the same serial slot. Move both records across the physical ring end. */
static void check_interleaved_turns(void)
{
#define LEFT(s) "\033[36m[log_drain]\033[0m " s "\n"
#define RIGHT(s) "\033[36m[unknown]\033[0m " s "\n"
    static const char expected[] =
        LEFT("a") LEFT("b") LEFT("c") LEFT("d")
        RIGHT("1") RIGHT("2") RIGHT("3") RIGHT("4")
        LEFT("abcdefgh?") LEFT("f") LEFT("g") LEFT("h")
        RIGHT("12345678?") RIGHT("6") RIGHT("7") RIGHT("8")
        LEFT("xyz") RIGHT("987");
#undef LEFT
#undef RIGHT
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    assert(serial_ready && serial_slot == 1);
    assert(get_or_create_ring_state(13, 0));
    assert(get_or_create_ring_state(999, 1));
    ld_ring_header_t *left = (void *)rings;
    ld_ring_header_t *right = (void *)(rings + RING_SIZE);
    for (unsigned i = 0; i < RING_BUF_SIZE; ++i) {
        left->head = left->tail = i;
        right->head = right->tail = RING_BUF_SIZE - 1 - i;
        append_ring(0, "a\nb\nc\nd\nabcdefgh\177\nf\ng\nh\nxyz\n");
        append_ring(1, "1\n2\n3\n4\n12345678\033\n6\n7\n8\n987\n");
        output_len = write_calls = 0;
        drain_all();
        assert(left->head == left->tail && right->head == right->tail);
        assert(write_calls == 18 && output_len == sizeof(expected) - 1);
        assert(!memcmp(output, expected, output_len));
    }
    puts("PASS: two tagged producers across three turns at all 4080 ring offsets");
}

static void check_port_labels(void)
{
    setup();
    memcpy(shared, "x\n", 2);
    for (unsigned i = 0; i <= 65536; ++i) {
        uint32_t port = i == 65536 ? UINT32_MAX : i;
        char expected[32] = "x\n";
        if (port) snprintf(expected, sizeof(expected), "[port%u] x\n", port);
        output_len = 0;
        log_serial_driver_port(port);
        if (output_len != strlen(expected) || memcmp(output, expected, output_len)) {
            fprintf(stderr, "port %u expected %sreceived %.*s", port, expected,
                    (int)output_len, output);
            assert(0);
        }
    }
    puts("PASS: PL011 decimal ports 0..65535 and UINT32_MAX, payload count and slot reuse");
}

int main(void)
{
    check_port_labels();
    check_interleaved_turns();
    check_fragment_wrap();
    check_byte_lanes();
    check_fragment_handoff();
    check_concurrent_drain();
    check_line_pairs();
    check_pair_backpressure();
    check_tagged_receipts();
    check_snapshot_wrap();
    setup();
    log_serial_driver_reserve(0); /* Exercise a nonzero slot and preserve another client's data. */
    uart_puts("release log\n");
    assert(serial_ready && serial_slot == 1);
    assert(output_len == strlen("release log\n"));
    assert(memcmp(output, "release log\n", output_len) == 0);
    assert(write_calls == 1);
    for (size_t i = 0; i < SERIAL_SHMEM_SLOT_STRIDE; i++) assert(shared[i] == 0xA5);

    output_len = 0;
    write_calls = 0;
    char long_line[601];
    for (size_t i = 0; i < sizeof(long_line) - 1; i++) long_line[i] = 'a' + i % 26;
    long_line[600] = 0;
    uart_puts(long_line);
    assert(output_len == 600 && write_calls == 2);
    assert(memcmp(output, long_line, 600) == 0);

    /* Exercise ring drain, including its tag, through the same UART sink. */
    setup();
    ld_ring_header_t *hdr = (ld_ring_header_t *)rings;
    hdr->magic = LOG_RING_MAGIC;
    memcpy(rings + RING_HEADER_SIZE, "hello\n", 6);
    hdr->head = 6;
    sel4_msg_t req = {0}, rep = {0};
    req.opcode = OP_LOG_WRITE;
    req.length = 8;
    data_wr32(req.data, 4, 13); /* log_drain */
    assert(log_drain_dispatch_one(0, &req, &rep) == SEL4_ERR_OK);
    const char expected[] = "\033[36m[log_drain]\033[0m hello\n";
    assert(output_len == sizeof(expected) - 1);
    assert(memcmp(output, expected, output_len) == 0);
    assert(hdr->tail == hdr->head);

    /* Partial lines stay with their owner, even when slots register out of order. */
    setup();
    append_ring(7, "first-");
    assert(flush_ring(7, 13) == SEL4_ERR_OK && output_len == 0);
    append_ring(2, "second\n");
    assert(flush_ring(2, 999) == SEL4_ERR_OK);
    append_ring(7, "line\n");
    drain_all();
    const char interleaved[] = "\033[36m[unknown]\033[0m second\n"
                               "\033[36m[log_drain]\033[0m first-line\n";
    assert(output_len == sizeof(interleaved) - 1);
    assert(!memcmp(output, interleaved, output_len));
    /* One wake must finish a flood without making a quiet peer wait for it. */
    setup();
    log_serial_driver_reserve(0);
    try_serial_init();
    assert(get_or_create_ring_state(13, 7));
    assert(get_or_create_ring_state(999, 2));
    append_ring(7, "0\n1\n2\n3\n4\n5\n6\n7\n8\n");
    append_ring(2, "peer\n");
    drain_all();
#define BUSY(n) "\033[36m[log_drain]\033[0m " #n "\n"
    const char turns[] = BUSY(0) BUSY(1) BUSY(2) BUSY(3)
                         "\033[36m[unknown]\033[0m peer\n"
                         BUSY(4) BUSY(5) BUSY(6) BUSY(7) BUSY(8);
#undef BUSY
    drain_all();
    assert(output_len == sizeof(turns) - 1);
    assert(!memcmp(output, turns, output_len));


    /* Bad cursors are rejected without output or blocking a healthy client. */
    setup();
    hdr = (ld_ring_header_t *)(rings + 7 * RING_SIZE);
    hdr->magic = LOG_RING_MAGIC;
    hdr->head = UINT32_MAX;
    assert(flush_ring(7, 13) == SEL4_ERR_BAD_ARG);
    assert(output_len == 0 && hdr->head == UINT32_MAX && hdr->tail == 0);
    hdr->head = 0; hdr->tail = RING_BUF_SIZE;
    assert(flush_ring(7, 13) == SEL4_ERR_BAD_ARG && output_len == 0);
    append_ring(2, "healthy\n");
    assert(flush_ring(2, 999) == SEL4_ERR_OK);
    const char healthy[] = "\033[36m[unknown]\033[0m healthy\n";
    assert(output_len == sizeof(healthy) - 1 && !memcmp(output, healthy, output_len));

    /* Chunk boundaries preserve every input byte. */
    setup();
    char chunk[257]; memset(chunk, 'x', 255); chunk[255] = 'y'; chunk[256] = 0;
    append_ring(0, chunk);
    append_ring(0, "\n");
    assert(flush_ring(0, 13) == SEL4_ERR_OK);
    const char tag[] = "\033[36m[log_drain]\033[0m ";
    assert(write_calls == 2);
    assert(output_len == 2 * (sizeof(tag) - 1) + 258);
    assert(!memcmp(output, tag, sizeof(tag) - 1));
    for (size_t i = sizeof(tag) - 1; i < sizeof(tag) - 1 + 255; i++) assert(output[i] == 'x');
    assert(output[output_len - 2] == 'y' && output[output_len - 1] == '\n');

    setup();
    for (unsigned i = 0; i < SERIAL_MAX_CLIENTS; i++) log_serial_driver_reserve(i);
    uart_puts("no free slot\n");
    assert(!serial_ready && output_len == 0 && write_calls == 0);
    setup();
    log_serial_driver_check_owners();
    setup();
    truncate_ack = true;
    uart_puts("ambiguous\n");
    assert(unconfirmed == 1 && write_calls == 1);
    uart_puts("withheld\n");
    assert(unconfirmed == 2 && write_calls == 2);
    truncate_ack = false;
    output_len = 0;
    uart_puts("recovered\n");
    const char recovered[] = "\n[log_drain] unconfirmed serial messages=0x00000002\nrecovered\n";
    assert(unconfirmed == 0 && write_calls == 4);
    assert(output_len == sizeof(recovered)-1 && !memcmp(output, recovered, output_len));
    puts("PASS: log UART round-trip, badge ownership, slot reuse, framing, chunking, per-client lines, bounded corrupt rings, exhaustion");
    return 0;
}
#endif
