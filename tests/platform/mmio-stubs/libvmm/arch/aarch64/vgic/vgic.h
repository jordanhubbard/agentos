#pragma once
#include <stdbool.h>
#include <stddef.h>

/* Host MMIO dispatcher test has no platform distributor mapping. */
bool vgic_irq_is_inflight(size_t vcpu_id, int irq);
