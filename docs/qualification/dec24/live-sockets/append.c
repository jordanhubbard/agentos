// SPDX-License-Identifier: BSD-2-Clause
#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { RECORDS = 128, SIZE = 256 };
static uint64_t now(void) {
    struct timespec ts;
    assert(!clock_gettime(CLOCK_MONOTONIC, &ts));
    return (uint64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}
static int compare(const void *a, const void *b) {
    uint64_t x = *(const uint64_t *)a, y = *(const uint64_t *)b;
    return (x > y) - (x < y);
}
int main(void) {
    for (int round = 0; round < 6; ++round) {
        int sync = round == 1 || round == 2;
        char path[] = "events.XXXXXX";
        int fd = mkstemp(path);
        assert(fd >= 0);
        int fixed = round == 4 || round == 5;
        if (fixed) {
            char padding[RECORDS * SIZE] = {0};
            assert(write(fd,padding,sizeof padding)==sizeof padding && !fdatasync(fd));
        }
        assert(!close(fd));
        char records[RECORDS][SIZE], check[SIZE];
        uint64_t times[RECORDS];
        for (int i = 0; i < RECORDS; ++i) {
            memset(records[i],i,SIZE);
            uint64_t start = now();
            fd = open(path,O_WRONLY | (fixed ? 0 : O_APPEND) | O_CREAT | (sync ? O_DSYNC : 0),0600);
            assert(fd >= 0);
            if (fixed) assert(pwrite(fd,records[i],SIZE,(off_t)i*SIZE)==SIZE);
            else assert(write(fd,records[i],SIZE)==SIZE);
            assert(sync || !fdatasync(fd));
            assert(!close(fd));
            times[i] = now()-start;
        }
        fd = open(path,O_RDONLY);
        assert(fd >= 0);
        for (int i = 0; i < RECORDS; ++i)
            assert(read(fd,check,SIZE)==SIZE && !memcmp(check,records[i],SIZE));
        assert(read(fd,check,SIZE)==0 && !close(fd) && !unlink(path));
        qsort(times,RECORDS,sizeof(*times),compare);
        printf("{\"round\":%d,\"method\":\"%s\",\"median_ns\":%llu,\"p99_ns\":%llu}\n",
               round,fixed ? "prewritten" : sync ? "O_DSYNC" : "fdatasync",
               (unsigned long long)((times[63]+times[64])/2),
               (unsigned long long)times[126]);
    }
}
