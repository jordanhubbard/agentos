// SPDX-License-Identifier: BSD-2-Clause
#define main pc_entry
#include "pc.c"
#undef main
#include <assert.h>

int main(void)
{
    uint64_t tick = 0;
    strcpy(logbuf, verified);
    for (int i = 0; i < 5; ++i) strcat(logbuf, started);
    strcat(logbuf, prompt);
    strcat(logbuf, "000000000000000b\n");
    assert(valid_console(&tick, 0) && tick == 11);
    assert(!valid_console(&tick, 1));
    size_t end = strlen(logbuf);
    strcat(logbuf, started);
    assert(!valid_console(&tick, 0));
    logbuf[end] = 0;
    strcat(logbuf, grant);
    strcat(logbuf, started);
    strcat(logbuf, started);
    for (size_t i = 1; i < sizeof required / sizeof required[0]; ++i) {
        assert(!valid_console(&tick, 1));
        strcat(logbuf, required[i]);
    }
    assert(valid_console(&tick, 1) && !valid_console(&tick, 0));
    ++tick;
    assert(!valid_console(&tick, 1));
    --tick;
    char *first = strstr(logbuf, started);
    *first = '!';
    assert(!valid_console(&tick, 1));
    *first = '[';
    strcat(logbuf, prompt);
    assert(!valid_console(&tick, 1));
    puts("PC receipt prefix, starts, challenge and completion checks passed");
    return 0;
}
