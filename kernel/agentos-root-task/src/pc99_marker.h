#pragma once
#include <stdint.h>
#include <stdbool.h>

/* Pinned seL4 multiboot2_fb payload. libsel4 only forward declares it.
 * No channel masks survive. Green and white work with RGB and BGR. */
typedef struct __attribute__((packed)) {
    uint64_t addr;
    uint32_t pitch, width, height;
    uint8_t bpp, type;
} pc99_fb_t;

static inline bool pc99_scanout(const uint8_t *data, uint64_t left, uint64_t tag,
                                pc99_fb_t *out)
{
    bool found = false;
    while (left) {
        uint64_t header[2];
        if (left < sizeof header) return false;
        __builtin_memcpy(header, data, sizeof header);
        uint64_t len = header[1];
        if (len < sizeof header || len > left) return false;
        if (header[0] == tag) {
            if (found || len != sizeof header + sizeof *out) return false;
            __builtin_memcpy(out, data + sizeof header, sizeof *out);
            found = true;
        }
        data += len;
        left -= len;
    }
    return found && out->type == 1 && out->bpp == 32 &&
           out->width >= 512 && out->width <= 4096 && out->height >= 16 &&
           out->height <= 4096 && out->pitch >= 4 * out->width &&
           out->pitch <= 16384 && !(out->pitch & 3) &&
           out->addr && !(out->addr & 4095) &&
           out->addr <= UINT64_MAX - (uint64_t)out->pitch * out->height;
}
