#define main lab_main
#include "custody.c"
#undef main
#include <assert.h>
int main(void) {
    assert(!extent_count(FRAME) && !extent_count(UINT32_MAX));
    for (unsigned count = 1; count <= WRITE_LIMIT; ++count) {
        assert(extent_count(WRITE_BASE + count) == count);
        assert(valid_extent(GUEST_SECTORS - count,count));
        assert(!valid_extent(GUEST_SECTORS - count + 1,count));
        assert(!valid_extent(UINT32_MAX,count));
    }
    assert(!valid_extent(0,0) && !valid_extent(0,WRITE_LIMIT + 1));
    assert(!extent_count(WRITE_BASE + WRITE_LIMIT + 1));
    puts("extent bounds passed");
}
