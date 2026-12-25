/* Exercise each possible snapshot start against the host UART dispatcher. */
#define main log_serial_standard_main
#include "../../../../tests/platform/test_log_serial.c"
#undef main

int main(void)
{
    static const char blank[] = "\033[36m[log_drain]\033[0m \n";
    static const char late[] = "\033[36m[log_drain]\033[0m late\n";
    for (unsigned start = 0; start < RING_BUF_SIZE; start++) {
        setup();
        log_serial_driver_reserve(0);
        try_serial_init();
        log_ring_state_t *state = get_or_create_ring_state(13, 7);
        assert(state);
        volatile ld_ring_header_t *h = get_ring(7);
        h->magic = LOG_RING_MAGIC;
        h->head = h->tail = start;
        memset((void *)get_ring_buf(7), '\n', RING_BUF_SIZE);
        h->head = (start + RING_BUF_SIZE - 1) % RING_BUF_SIZE;
        drain_cursor_t cursor;
        assert(begin_drain(7, state, &cursor));
        for (unsigned left = RING_BUF_SIZE - 1; left;) {
            output_len = 0;
            assert(h->tail == start);
            unsigned lines = left < 4 ? left : 4;
            left -= lines;
            assert(drain_turn(7, state, &cursor) == (left != 0));
            assert(output_len == lines * (sizeof(blank) - 1));
            for (unsigned j = 0; j < lines; j++)
                assert(!memcmp(output + j * (sizeof(blank) - 1), blank, sizeof(blank) - 1));
            /* An invalid cursor rewrite cannot extend a pending turn. */
            h->head = UINT32_MAX;
        }
        assert(h->tail == cursor.head && state->bytes_total == RING_BUF_SIZE - 1);
        h->head = h->tail;
        output_len = 0;
        append_ring(7, "\n\n\n\n\n");
        assert(begin_drain(7, state, &cursor));
        assert(drain_turn(7, state, &cursor));
        append_ring(7, "late\n");
        assert(!drain_turn(7, state, &cursor));
        assert(output_len == 5 * (sizeof(blank) - 1) && h->tail != h->head);
        output_len = 0;
        drain_all();
        assert(h->tail == h->head && output_len == sizeof(late) - 1);
        assert(!memcmp(output, late, output_len));
    }
    printf("PASS %u origins, full ring, cursor rewrite and late append\n", RING_BUF_SIZE);
    return 0;
}
