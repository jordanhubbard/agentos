// SPDX-License-Identifier: BSD-2-Clause
#define main pc_entry
#include "pc.c"
#undef main
#include <assert.h>
static void test_claim(void)
{
    const char *id = "12345678123456781234567812345678";
    assert(hex_id(id) && !hex_id(id + 1) && !hex_id("1234567812345678123456781234567;"));
    FILE *file = tmpfile();
    assert(file);
    int fd = fileno(file);
    uint64_t tick = 0;
    char record[CLAIM_LEN + 1];
    assert(snprintf(record, sizeof record, "%s%016x", id, 11) == CLAIM_LEN);
    for (int i = 0; i <= CLAIM_LEN; ++i) {
        assert(ftruncate(fd, 0) == 0 && pwrite(fd, record, i, 0) == i);
        assert(lseek(fd, 0, SEEK_SET) == 0);
        assert(read_claim(fd, id, &tick) == (i == CLAIM_LEN));
    }
    assert(tick == 11);
    assert(lseek(fd, 0, SEEK_SET) == 0);
    assert(!read_claim(fd, "12345678123456781234567812345679", &tick));
    for (int i = 0; i < 2; ++i) {
        assert(pwrite(fd, i == 0 ? "0" : "x", 1, CLAIM_LEN - 1) == 1);
        assert(lseek(fd, 0, SEEK_SET) == 0 && !read_claim(fd, id, &tick));
    }
    assert(pwrite(fd, record, sizeof record, 0) == (ssize_t)sizeof record);
    assert(lseek(fd, 0, SEEK_SET) == 0 && !read_claim(fd, id, &tick));
    assert(!fclose(file));
    puts("PC claim length, ID, zero and invalid challenge refusals passed");
}


int main(void)
{
    uint64_t tick = 0;
    test_claim();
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
