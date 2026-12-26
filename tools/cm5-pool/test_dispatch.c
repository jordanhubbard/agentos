// SPDX-License-Identifier: BSD-2-Clause
// Cross-check the six independent VM consoles against the coordinator.
// These are trusted lab captures. A compromised guest can forge its log.
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { WORKERS = 6, TILES = 24, WORDS = 8192 };
static char file[16];
static unsigned row;
#define CHECK(x)                                                               \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "%s:%u: dispatch check failed: %s\n", file, row, #x);    \
      exit(1);                                                                 \
    }                                                                          \
  } while (0)

static bool prefix(const char *s, const char *label) {
  return !strncmp(s, label, strlen(label));
}

// Accept only canonical records, including the attempt and all four fields.
static bool dispatch(const char *s, unsigned tile, unsigned attempt) {
  char record[64];
  snprintf(record, sizeof(record), "CM5_DISPATCH 2 %u %u %u", tile * WORDS,
           WORDS, attempt);
  return !strcmp(s, record);
}

int main(int argc, char **argv) {
  CHECK(argc == 3 && (!strcmp(argv[1], "arm") || !strcmp(argv[1], "mixed")));
  bool late = !strcmp(argv[2], "late");
  CHECK(late || (strlen(argv[2]) == 1 && strchr("012", argv[2][0])));
  unsigned lost = late ? 2 : argv[2][0] - '0'; // slot with no credit
  bool mixed = !strcmp(argv[1], "mixed");
  bool seen[TILES] = {false}, retry = false, credited = false;
  unsigned counts[WORKERS] = {0};
  for (unsigned slot = 0; slot <= WORKERS; ++slot) {
    snprintf(file, sizeof(file), "%u.log", slot);
    row = 0;
    FILE *f = fopen(file, "r");
    CHECK(f);
    unsigned probes = 0, expected = slot ? 1 : (mixed ? 3 : 2);
    bool stopped = false, expired = false, discarded = false;
    char line[1024];
    while (fgets(line, sizeof(line), f)) {
      ++row;
      size_t n = strlen(line);
      CHECK(n && line[n - 1] == '\n');
      line[--n] = 0;
      if (n && line[n - 1] == '\r')
        line[--n] = 0;
      if (prefix(line, "CM5_SHADER_READY")) {
        CHECK(slot < WORKERS && !stopped && !counts[slot]);
        CHECK(!strcmp(line, "CM5_SHADER_READY 65535") && ++probes <= expected);
      } else if (prefix(line, "CM5_DISPATCH")) {
        CHECK(slot < WORKERS && !stopped && probes == expected);
        if (!counts[slot])
          CHECK(dispatch(line, slot, 0));
        if (lost && dispatch(line, lost, 1)) {
          CHECK(!slot && !retry);
          retry = true;
        } else {
          unsigned tile = 0;
          while (tile < TILES && !dispatch(line, tile, 0))
            ++tile;
          CHECK(tile < TILES && !seen[tile]);
          seen[tile] = true;
        }
        ++counts[slot];
      } else if (prefix(line, "reaped expired ")) {
        const char tag[] = "reaped expired tile after ";
        CHECK(late && slot == 2 && counts[slot] == 1 && !stopped && !expired);
        CHECK(prefix(line, tag));
        const char *ms = line + sizeof(tag) - 1;
        size_t digits = strspn(ms, "0123456789");
        CHECK(digits >= 5 && digits <= 9 && !strcmp(ms + digits, " ms"));
        CHECK(strtoul(ms, NULL, 10) >= 15000);
        expired = true;
      } else if (prefix(line, "discarded late ")) {
        CHECK(expired && !stopped && !discarded);
        CHECK(!strcmp(line, "discarded late tile"));
        discarded = true;
      } else if (prefix(line, "CM5_EXIT") ||
                 prefix(line, "CM5_WAIT_BOARD_LOSS")) {
        CHECK(!stopped);
        bool held = !late && lost == 2 && slot == 2;
        CHECK(discarded == (late && slot == 2));
        CHECK(!strcmp(line, held ? "CM5_WAIT_BOARD_LOSS" : "CM5_EXIT 0"));
        stopped = true;
      } else if (prefix(line, "{\"map\":2,")) {
        CHECK(slot == WORKERS && !credited && !stopped);
        char report[160];
        snprintf(report, sizeof(report),
                 "{\"map\":2,\"tiles\":24,\"retries\":%u,\"completed\":[%u,%u,%"
                 "u,%u,%u,%u]}",
                 lost ? 1u : 0u, counts[0], counts[1], counts[2], counts[3],
                 counts[4], counts[5]);
        CHECK(!strcmp(line, report));
        credited = true;
      }
    }
    CHECK(feof(f) && !ferror(f) && fclose(f) == 0 && stopped);
    if (slot < WORKERS) {
      CHECK(counts[slot] && probes == expected);
      if (lost && slot == lost) {
        CHECK(counts[slot] == 1);
        counts[slot] = 0; // A partial or expired result earns no credit.
      }
    }
  }
  for (unsigned i = 0; i < TILES; ++i)
    CHECK(seen[i]);
  CHECK(credited && retry == (lost != 0));
  printf("{\"dispatches\":%u,\"credited\":24,\"matched\":true}\n",
         TILES + retry);
}
