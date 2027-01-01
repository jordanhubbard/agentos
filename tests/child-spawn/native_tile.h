/* SPDX-License-Identifier: BSD-2-Clause */
/* Private parent state. The child only sees its own frame. */
#pragma once
#include "contracts/compute_tile.h"
#include "pool.h"

static void run_generation(uint64_t generation);
static struct {
    const uint32_t *input;
    uint32_t *output;
    const char *failure;
    uint32_t offset, count, generation, steps;
} tile;

static void prepare_tile(uint32_t generation)
{
    volatile struct aos_tile *request =
        (volatile void *)(AOS_CHILD_SPAWN_PARENT_SCRATCH_VA + AOS_TILE_REQUEST);
    request->generation = generation;
    if (generation <= AOS_TILE_PROBES) {
        request->count = 1;
        switch (generation) {
        case 1: request->generation = 0; break;
        case 2: request->count = 0; break;
        case 3: request->count = AOS_TILE_WORDS + 1; break;
        case 4: request->offset = UINT32_MAX; break;
        }
        return;
    }
    request->offset = tile.offset;
    request->count = tile.count;
    for (unsigned i = 0; i < tile.count; i++)
        request->words[i] = tile.input[tile.offset + i];
}

/* Called only after revoking the child mapping and deleting its slot.
 * Never trust the response as an offset, length or pointer. */
static const char *accept_tile(uint32_t generation)
{
    const volatile struct aos_tile *reply =
        (const volatile void *)(AOS_CHILD_SPAWN_PARENT_SCRATCH_VA + AOS_TILE_REPLY);
    if (reply->generation != generation)
        return "[child-spawn-parent] FAIL tile generation\n";
    if (generation <= AOS_TILE_PROBES) {
        if (reply->status != AOS_TILE_DENIED || reply->count || reply->offset)
            return "[child-spawn-parent] FAIL tile admitted\n";
        for (unsigned i = 0; i < AOS_TILE_WORDS; i++)
            if (reply->words[i]) return "[child-spawn-parent] FAIL denial payload\n";
        return 0;
    }
    if (reply->status != AOS_TILE_OK || reply->offset != tile.offset ||
        reply->count != tile.count)
        return "[child-spawn-parent] FAIL tile identity\n";
    if (!aos_tile_copy_stencil(reply, tile.input + tile.offset,
                               tile.output + tile.offset, tile.count))
        return "[child-spawn-parent] FAIL tile payload\n";
    return 0;
}

#ifdef AGENTOS_TILE_LINK
#include "tile_link.h"
#else
#include "map_ranges.h"
void pool_map(enum pool_stage stage, const uint32_t *input, uint32_t *output,
              uint32_t count)
{
    /* The caller sees a complete map only after every child has been
     * checked and its generation pool revoked. This parent is single-threaded. */
    static uint32_t staged[AOS_TILE_POINTS];
    if (stage != CPU_ONLY || !input || count != AOS_TILE_POINTS ||
        !pool_ranges_valid(input, output, count) || tile.steps >= 6)
        fail("[child-spawn-parent] FAIL native map shape\n");
    tile.input = input;
    tile.output = staged;
    for (tile.offset = 0; tile.offset < count; tile.offset += tile.count) {
        tile.count = count - tile.offset;
        if (tile.count > AOS_TILE_WORDS) tile.count = AOS_TILE_WORDS;
        run_generation(++tile.generation);
    }
    for (unsigned i = 0; i < count; ++i) output[i] = staged[i];
}

void native_step(unsigned step, unsigned sum)
{
    if (step != ++tile.steps) fail("[child-spawn-parent] FAIL stencil order\n");
    begin_numeric_row("native-stencil ");
    decimal(step);
    serial_log_putc(&log_channel, ' ');
    decimal(sum);
    serial_log_putc(&log_channel, '\n');
}

static void native_workload(void)
{
    for (unsigned i = 1; i <= AOS_TILE_PROBES; i++) run_generation(i);
    tile.generation = AOS_TILE_PROBES;
    if (pool_main() || tile.steps != 6 || tile.generation != AOS_CHILD_GENERATIONS)
        fail("[child-spawn-parent] FAIL native stencil\n");
    serial_log_puts(&log_channel, "[child-spawn-parent] native 4 denied 96 tiles verified\n");
}
#endif
