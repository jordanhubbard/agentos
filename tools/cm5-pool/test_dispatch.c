// SPDX-License-Identifier: BSD-2-Clause
// Cross-check the six independent VM consoles against the coordinator.
// These are trusted lab captures. A compromised guest can forge its log.
#include <errno.h>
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

// These monotonic times are comparable only within the same guest.
static unsigned long long millis(const char *value) {
  CHECK(*value >= '0' && *value <= '9' && (value[0] != '0' || !value[1]));
  errno = 0;
  char *end;
  unsigned long long ms = strtoull(value, &end, 10);
  CHECK(!errno && !*end);
  return ms;
}

static const char *const steps[] = {"begin ", "reference ", "instance ",
                                    "device ", "pipeline ", "fence ",
                                    "verified "};
enum { STEPS = sizeof(steps) / sizeof(steps[0]) };

int main(int argc, char **argv) {
  bool confirmed = argc == 4 && !strcmp(argv[3], "confirmed");
  bool timed = confirmed || (argc == 4 && !strcmp(argv[3], "timed"));
  bool cut = timed && !strcmp(argv[1], "fleet") && !strcmp(argv[2], "2");
  bool fleet = cut || (timed && !strcmp(argv[1], "fleet") && !strcmp(argv[2], "0"));
  CHECK(!confirmed || fleet);
  CHECK((argc == 3 || timed) &&
        (fleet || !strcmp(argv[1], "arm") || !strcmp(argv[1], "mixed")));
  bool late = !strcmp(argv[2], "late");
  CHECK(late || (strlen(argv[2]) == 1 && strchr("012", argv[2][0])));
  unsigned lost = late ? 2 : argv[2][0] - '0'; // slot with no credit
  bool mixed = !strcmp(argv[1], "mixed");
  bool seen[TILES] = {false}, retry = false, credited = false;
  unsigned loss_step = 0;
  bool partial = false, retried = false;
  unsigned counts[WORKERS] = {0};
  for (unsigned slot = 0; slot <= WORKERS; ++slot) {
    if (fleet) {
      const char *names[] = {"arm0", "x86-1", "arm2", "x86-3",
                             "arm4", "x86-5", "coordinator"};
      const char *name = names[slot];
      if (cut && (slot == 2 || slot == 3))
        name = slot == 2 ? "x86-2" : "arm3";
      snprintf(file, sizeof(file), "%s.log", name);
    } else
      snprintf(file, sizeof(file), "%u.log", slot);
    row = 0;
    FILE *f = fopen(file, "r");
    CHECK(f);
    unsigned probes = 0, expected = (slot || fleet) ? 1 : (mixed ? 3 : 2);
    unsigned step = 0;
    bool arch = false;
    unsigned policies = 0, fields = 0;
    unsigned long long last = 0;
    bool stopped = false, expired = false, discarded = false, cpu = false;
    char line[1024];
    while (fgets(line, sizeof(line), f)) {
      ++row;
      size_t n = strlen(line);
      CHECK(n && line[n - 1] == '\n');
      line[--n] = 0;
      if (n && line[n - 1] == '\r')
        line[--n] = 0;
      if ((cut || confirmed) && prefix(line, "CM5_ARCH")) {
        bool arm = cut ? (slot == 0 || slot == 3 || slot == 4) : slot % 2 == 0;
        CHECK(slot < WORKERS && !arch && !probes && !step &&
              !strcmp(line, arm ? "CM5_ARCH aarch64" : "CM5_ARCH x86_64"));
        arch = true;
      } else if (confirmed && prefix(line, "CM5_POLICY")) {
        char policy[64];
        CHECK(!stopped && policies < 2);
        if (slot == WORKERS) {
          CHECK(fields == policies);
          snprintf(policy, sizeof(policy), "CM5_POLICY ready %u 17 6", policies + 1);
        } else {
          CHECK(arch && probes == 1 && !step && !counts[slot]);
          snprintf(policy, sizeof(policy), "CM5_POLICY applied %u 17 %u", policies + 1, slot);
        }
        CHECK(!strcmp(line, policy));
        ++policies;
      } else if (confirmed && prefix(line, "{\"map\":1,")) {
        CHECK(slot == WORKERS && policies == 1 && !cpu && !fields && !stopped);
        const char header[] = "{\"map\":1,\"tiles\":24,\"retries\":0,\"completed\":[";
        CHECK(prefix(line, header));
        const char *p = line + sizeof(header) - 1;
        unsigned total = 0;
        for (unsigned i = 0; i < WORKERS; ++i) {
          CHECK(*p >= '1' && *p <= '9');
          unsigned tiles = *p++ - '0';
          if (*p >= '0' && *p <= '9')
            tiles = tiles * 10 + (*p++ - '0');
          total += tiles;
          CHECK(*p++ == (i + 1 == WORKERS ? ']' : ','));
        }
        CHECK(total == TILES && !strcmp(p, "}"));
        cpu = true;
      } else if (confirmed && prefix(line, "{\"field\":")) {
        CHECK(slot == WORKERS && !stopped && fields < 2 && policies == fields + 1);
        CHECK(cpu && credited == (fields == 1));
        char field[160];
        snprintf(field, sizeof(field),
                 "{\"field\":\"mandelbrot\",\"stage\":\"%s\",\"pixels\":196608,"
                 "\"capped\":44979,\"errors\":0,\"verified\":true}",
                 fields ? "compute" : "cpu");
        CHECK(!strcmp(line, field));
        ++fields;
      } else if (timed && prefix(line, "CM5_PROBE_")) {
        CHECK(!(cut || confirmed) || arch);
        CHECK(slot < WORKERS && !stopped && !counts[slot]);
        if (step == STEPS + 1) {
          const char *tag = "CM5_PROBE_REAP_MS ";
          CHECK(prefix(line, tag));
          // The supervisor interval starts after pidfd acquisition. The
          // child can start earlier and cleanup can end after the deadline.
          CHECK(millis(line + strlen(tag)) > 0);
          step = 0;
        } else {
          const char *tag = "CM5_PROBE_STEP ";
          CHECK(step < STEPS && probes < expected && prefix(line, tag));
          const char *field = line + strlen(tag);
          CHECK(prefix(field, steps[step]));
          unsigned long long ms = millis(field + strlen(steps[step]));
          CHECK(ms >= last);
          last = ms;
          ++step;
        }
      } else if (prefix(line, "CM5_SHADER_READY")) {
        if (timed) {
          CHECK(step == STEPS);
          ++step;
        }
        CHECK(slot < WORKERS && !stopped && !counts[slot]);
        CHECK(!strcmp(line, "CM5_SHADER_READY 65535") && ++probes <= expected);
      } else if (prefix(line, "CM5_DISPATCH")) {
        CHECK(!confirmed || policies == 2);
        CHECK(!step && slot < WORKERS && !stopped && probes == expected);
        if (!counts[slot])
          CHECK(dispatch(line, slot, 0));
        if (lost && dispatch(line, lost, 1)) {
          CHECK((late ? slot != lost : slot == 0) && !retry);
          retry = true;
        } else {
          unsigned tile = 0;
          while (tile < TILES && !dispatch(line, tile, 0))
            ++tile;
          CHECK(tile < TILES && !seen[tile]);
          seen[tile] = true;
        }
        ++counts[slot];
      } else if (cut && prefix(line, "cut slot ")) {
        CHECK(slot == 2 && !partial && !stopped && counts[slot] == 1 &&
              !strcmp(line, "cut slot 2 map 2 offset 16384 after 16384 of 32768 bytes"));
        partial = true;
      } else if (cut && prefix(line, "CM5_RETRY")) {
        CHECK(slot == 0 && retry && !retried && !stopped &&
              !strcmp(line, "CM5_RETRY 0 2 16384 8192"));
        retried = true;
      } else if (cut && (prefix(line, "CM5_PENDING") ||
                         prefix(line, "discarded ") || prefix(line, "lost "))) {
        const char *sequence[] = {"CM5_PENDING 2 2 16384 16404 23",
                                  "discarded 16404 partial bytes at 23 completed tiles",
                                  "lost 2 map 2 offset 16384"};
        CHECK(slot == WORKERS && !credited && loss_step < 3 &&
              !strcmp(line, sequence[loss_step]));
        ++loss_step;
      } else if (prefix(line, "reaped expired ")) {
        const char tag[] = "reaped expired tile after ";
        CHECK(late && slot == 2 && counts[slot] == 1 && !stopped && !expired);
        CHECK(prefix(line, tag));
        const char *ms = line + sizeof(tag) - 1;
        size_t digits = strspn(ms, "0123456789");
        CHECK(ms[0] != '0' && digits >= 5 && digits <= 9 &&
              !strcmp(ms + digits, " ms"));
        CHECK(strtoul(ms, NULL, 10) >= 15000);
        expired = true;
      } else if (prefix(line, "discarded late ")) {
        CHECK(expired && !stopped && !discarded);
        CHECK(!strcmp(line, "discarded late tile"));
        discarded = true;
      } else if (fleet && slot == WORKERS && prefix(line, "{\"backend\":")) {
        CHECK(!confirmed || fields == 2);
        const char *expected = "{\"backend\":\"software\",\"maps\":2,\"status\":0}";
        if (confirmed)
          expected = cut
              ? "{\"backend\":\"software\",\"maps\":2,\"status\":0,\"finish_confirmed\":59,\"finish_unconfirmed\":4}"
              : "{\"backend\":\"software\",\"maps\":2,\"status\":0,\"finish_confirmed\":63,\"finish_unconfirmed\":0}";
        CHECK(!stopped && credited && !strcmp(line, expected));
        stopped = true;
      } else if (prefix(line, "CM5_EXIT") ||
                 prefix(line, "CM5_WAIT_BOARD_LOSS")) {
        CHECK(!stopped && (!fleet || slot < WORKERS));
        bool held = !late && lost == 2 && slot == 2;
        CHECK(!cut || !held || partial);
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
      CHECK(!step && counts[slot] && probes == expected);
      if (lost && slot == lost) {
        CHECK(counts[slot] == 1);
        counts[slot] = 0; // A partial or expired result earns no credit.
      }
    }
  }
  for (unsigned i = 0; i < TILES; ++i)
    CHECK(seen[i]);
  CHECK(credited && retry == (lost != 0));
  CHECK(!cut || (partial && retried && loss_step == 3));
  printf("{\"dispatches\":%u,\"credited\":24,\"matched\":true}\n",
         TILES + retry);
}
