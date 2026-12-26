#include <assert.h>
#include "pc99_marker.h"

int main(void)
{
    struct __attribute__((packed)) record {
        uint64_t tag, length;
        pc99_fb_t fb;
    };
    struct record good = {4, sizeof good, {0xc0000000, 4096, 1024, 768, 32, 1}};
    struct record records[] = {good, good};
    pc99_fb_t out;
    const uint8_t *data = (const uint8_t *)records;
    for (unsigned i = 0; i < sizeof good; i++)
        assert(!pc99_scanout(data, i, 4, &out));
    assert(pc99_scanout(data, sizeof good, 4, &out) && out.addr == good.fb.addr);
    assert(!pc99_scanout(data, sizeof records, 4, &out));
    records[0].tag = 6;
    assert(pc99_scanout(data, sizeof records, 4, &out));
#define REJECT(field, value) do { records[0] = good; records[0].field = value; \
    assert(!pc99_scanout(data, sizeof good, 4, &out)); } while (0)
    REJECT(length, 0);
    REJECT(length, UINT64_MAX);
    REJECT(fb.addr, 1);
    REJECT(fb.addr, UINT64_MAX - 4095);
    REJECT(fb.bpp, 24);
    REJECT(fb.pitch, 4092);
    REJECT(fb.pitch, 4097);
    REJECT(fb.type, 2);
    REJECT(fb.height, 15);
    REJECT(fb.width, 511);
}
