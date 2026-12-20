#include <platform/guest_ring_cut.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(test) do { if (!(test)) { fprintf(stderr, "FAIL %s\n", #test); return 1; } } while (0)

int main(void)
{
    const uint64_t base = 0x40000000;
    struct virtq_desc desc[4] = {
        {base + 64, 32, 3, 2}, {base + 96, 16, 2, 0}, {base + 112, 16, 2, 0}
    };
    struct virtq_avail *a = calloc(1, sizeof(*a) + 4 * sizeof(uint16_t));
    CHECK(a);
    a->idx = 1;
    a->ring[3] = 0;
    a->ring[0] = 1;
    aos_ring_cut_t cut = {0};
    CHECK(aos_cut_span(&cut, base, 128, base, 64));
    CHECK(aos_cut_rx(&cut, base, 128, desc, a, 4, UINT16_MAX));
    CHECK(cut.count == 4);
    /* A different device cannot own the same bytes. */
    CHECK(!aos_cut_rx(&cut, base, 128, desc, a, 4, UINT16_MAX));
    for (unsigned i = 0; i < 10; ++i) {
        cut.count = 1;
        struct virtq_desc bad[4] = {desc[0], desc[1], desc[2]};
        a->idx = 1;
        switch (i) {
        case 0: bad[0].next = 0; break;
        case 1: bad[0].next = 4; break;
        case 2: bad[0].next = 1; break;
        case 3: bad[1].len = 0; break;
        case 4: bad[1].addr = base + 63; break;
        case 5: bad[1].addr = base + 95; break;
        case 6: bad[2].addr = UINT64_MAX; break;
        case 7: bad[2].flags = 6; break;
        case 8: bad[2].flags = 0; break;
        case 9: a->idx = 4; break;
        }
        CHECK(!aos_cut_rx(&cut, base, 128, bad, a, 4, UINT16_MAX));
    }
    free(a);
    puts("PASS: stopped RX ownership, wrap, alias and chain validation");
    return 0;
}
