// SPDX-License-Identifier: BSD-2-Clause
#pragma once
#include <sddf/serial/queue.h>

// Private one-client serial link. Each pair shares one page between
// exactly two trusted peers. RX travels toward the controller.
enum { ARM_PORT_CAPACITY = 256 };
typedef struct {
    serial_queue_t q;
    char data[ARM_PORT_CAPACITY];
} arm_fifo_t;
typedef struct { arm_fifo_t rx, tx; } arm_port_t;
_Static_assert(sizeof(arm_port_t) <= 4096, "queue page");

static inline serial_queue_handle_t arm_fifo(arm_fifo_t *fifo)
{
    return (serial_queue_handle_t){ .queue = &fifo->q,
        .capacity = ARM_PORT_CAPACITY, .data_region = fifo->data };
}
