// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include "contracts/compute_link.h"
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

enum { N = 6, TILES = AOS_LINK_RANGES };
static int bound_workers, pinned_gateway;
#ifdef CM5_NET_PROBE
#if !defined(CM5_ETHERNET) || CM5_NET_PROBE < 1 || CM5_NET_PROBE > 10
#error "parent fault probes require Ethernet and a mode in 1..10"
#endif
#define PARENT_FAULT "[rt] compute parent fault verified mode="
#endif
_Static_assert(AOS_LINK_POINTS == TILES * AOS_LINK_WORDS - 1,
               "only the last range is short");
static pid_t board[N], worker[N], root;
static char sock[N][108], port[8];
static const char *keys;
static int loss, unacked, requests, padding, wrong, child_fault, stalled;
static const char *response_fault;
static int silent_replay;
static int finish_probe, withdraw, confirm;
static int stop_end, stop_ack, archive_end;
static const char *pause_marker(void) {
  return stop_end ? "gateway paused after signing END"
       : stop_ack ? "gateway paused after board completion"
                  : "gateway paused before finish after map 6";
}
static int retire_withdraw, dispatch_withdraw, dispatch_expired;
static int signed_retire;
static const char *retire_marker(void) {
  return signed_retire ? "gateway paused after signing RETIRE"
                       : "gateway paused before retirement";
}
static int pause_dispatch(void) { return dispatch_withdraw || dispatch_expired; }
static int retire_parked(void) {
#if defined(CM5_NATIVE_RESTART_TEST) && !defined(CM5_ARCHIVE_PRE_RETIRE)
  return confirm;
#else
  return 0;
#endif
}
static unsigned restored, cut_map = 1, cut_after = 1, prior_map;
// The queue compacts pending ranges in ascending offset order. A slot
// with no range in the partial map starts on the next complete map.
static unsigned pending_tile(unsigned slot) {
  for (unsigned t = 0; t < TILES; ++t) {
    if (restored & (1u << t))
      continue;
    if (!slot)
      return t;
    slot--;
  }
  return TILES;
}
static unsigned prefix_for(unsigned slot) {
  unsigned start = prior_map ? prior_map : cut_map;
  return restored ? start - 1 + (pending_tile(slot) == TILES) : 0;
}
static unsigned unconfirmed_slots(void) {
  unsigned missing = withdraw || retire_withdraw ? 1u : 0u;
  for (unsigned i = 0; i < N; ++i)
    if (!retire_parked() && prefix_for(i) == AOS_LINK_MAPS)
      missing |= 1u << i;
  return missing;
}
static const char *resume_job;
static int interrupt_job;
#ifdef CM5_NATIVE_RESTART_TEST
// The 5/12 scenario forces a real hole in the saved set. The board
// executed offset 192, but the coordinator never received that reply.
static int gap_case(void) { return !restored && cut_map == 5 && cut_after == 12; }
static unsigned save_count(const char *text) {
  if (*text >= '1' && *text <= '9' && strlen(text) <= 2 &&
      strspn(text, "0123456789") == strlen(text)) {
    unsigned n = strtoul(text, NULL, 10);
    if (n <= TILES)
      return n;
  }
  return 0;
}
#endif
#define TEST(x)                                                                \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "failed line %d: %s\n", __LINE__, #x);                   \
      exit(1);                                                                 \
    }                                                                          \
  } while (0)

#ifdef CM5_CHECK_BUDGET
#include "test_tile_budget.h"
#endif
#ifdef CM5_AUTH
static unsigned matches(const char *, const char *);
#include "link_auth.h"
#endif
static void stop(pid_t *pid) {
  if (*pid > 0) {
    kill(*pid, SIGKILL);
    pid_t ended;
    do {
      ended = waitpid(*pid, NULL, 0);
    } while (ended < 0 && errno == EINTR);
#ifdef CM5_UART_FAULT
    if (ended == *pid)
      for (int i = 0; i < N; ++i)
        if (pid == board + i) fprintf(stderr, "UART reaped board %d\n", i);
#endif
    *pid = 0;
  }
}
static void cleanup(void) {
#ifdef CM5_AUTH
  OPENSSL_cleanse(launch_keys, sizeof(launch_keys));
#endif
  stop(&root);
  for (int i = 0; i < N; i++) {
    stop(worker + i);
    stop(board + i);
  }
}
static pid_t start(const char *log, char *const args[], int slot) {
  pid_t parent = getpid(), p = fork();
  TEST(p >= 0);
  if (!p) {
    if (prctl(PR_SET_PDEATHSIG, SIGKILL) || getppid() != parent ||
        !freopen(log, "w", stdout) || dup2(1, 2) < 0)
      _exit(125);
    if (slot >= 0 && setenv("CM5_BOARD", sock[slot], 1))
      _exit(125);
    // Only the worker under test reads the replaceable operator list.
    unsetenv("CM5_STOP_END");
    unsetenv("CM5_STOP_ACK");
    if (!slot && (stop_end || stop_ack) &&
        setenv(stop_end ? "CM5_STOP_END" : "CM5_STOP_ACK", "1", 1))
      _exit(125);
    if (pause_dispatch() && slot == 2 &&
        ((dispatch_withdraw && setenv("CM5_CRL", "local.der", 1)) ||
         setenv("CM5_PAUSE_SIGNED", "1", 1)))
      _exit(125);
    if ((finish_probe || retire_withdraw) && !slot && setenv("CM5_CRL", "local.der", 1))
      _exit(125);
#ifdef CM5_AUTH
    if (slot >= 0 && setenv("CM5_PRIOR_BOOT", loss ? "1" : "0", 1))
      _exit(125);
#endif
    if (loss && !wrong && !child_fault && !pause_dispatch() && slot == 2 &&
        setenv(unacked ? "CM5_CUT_GATEWAY" : "CM5_CUT_BOARD", "1", 1))
      _exit(125);
#ifdef CM5_NATIVE_RESTART_TEST
    if (interrupt_job && gap_case() && slot == 2 &&
        setenv("CM5_CUT_GATEWAY", "1", 1))
      _exit(125);
#endif
#ifdef CM5_AUTH
    if (slot >= 0)
      gateway_input(slot);
    OPENSSL_cleanse(launch_keys, sizeof(launch_keys));
#endif
    execvp(args[0], args);
    _exit(126);
  }
  return p;
}
static void expect(pid_t *pid, int rc) {
  int status;
  TEST(*pid > 0 && waitpid(*pid, &status, 0) == *pid);
  *pid = 0;
  TEST(WIFEXITED(status) && WEXITSTATUS(status) == rc);
}
static unsigned matches(const char *log, const char *part) {
  FILE *f = fopen(log, "r");
  if (!f)
    return 0;
  char line[2048];
  unsigned n = 0;
  while (fgets(line, sizeof(line), f))
    n += strstr(line, part) != NULL;
  fclose(f);
  return n;
}

// No further activity is allowed after the expected terminal records.
static void require_terminal(const char *log, const char *suffix) {
  FILE *f = fopen(log, "rb");
  size_t n = strlen(suffix);
  char buf[256];
  TEST(f && n && n < sizeof(buf));
  TEST(!fseek(f, -(long)(n + 1), SEEK_END));
  TEST(fgetc(f) == '\n' && fread(buf, n, 1, f) == 1);
  TEST(!memcmp(buf, suffix, n) && fgetc(f) == EOF && !ferror(f));
  TEST(!fclose(f));
}
#ifdef CM5_NET_PROBE
static void verify_fault(const char *serial, const char *done) {
  char expected[96], line[2048];
  snprintf(expected, sizeof(expected), PARENT_FAULT "%d ok", CM5_NET_PROBE);
  FILE *f = fopen(serial, "r");
  TEST(f);
  unsigned state = 0;
  while (fgets(line, sizeof(line), f)) {
    line[strcspn(line, "\r\n")] = 0;
    if (!strcmp(line, done)) {
      TEST(state == 0);
      state = 1;
    } else if (strstr(line, PARENT_FAULT)) {
      TEST(state == 1 && !strcmp(line, expected));
      state = 2;
    }
  }
  TEST(feof(f) && !ferror(f) && state == 2);
  TEST(!fclose(f));
}
#endif

// Reconstruct each output byte directly from the periodic initial state.
// Never use a gateway's completion message as evidence of a board result.
static unsigned reference[AOS_LINK_MAPS + 1][AOS_LINK_POINTS];
// Compare the coordinator's per-slot accounting with independently
// reconstructed native results. Never infer credits from a final sum.
static void verify_credit(unsigned credit[AOS_LINK_MAPS][N], unsigned maps) {
  FILE *f = fopen("root.log", "r");
  TEST(f);
  unsigned map = 0;
  char line[2048], expected[256];
  while (fgets(line, sizeof(line), f)) {
    TEST(strncmp(line, "{\"step\":", 8));
    if (strncmp(line, "{\"map\":", 7))
      continue;
    TEST(map < AOS_LINK_MAPS);
    unsigned *c = credit[map];
    map++;
    snprintf(expected, sizeof(expected),
             "{\"map\":%u,\"tiles\":%u,\"retries\":%u,\"completed\":[%u,%u,%u,%"
             "u,%u,%u]}\n",
             map, TILES, (unsigned)((loss || wrong) && map == 5), c[0], c[1], c[2], c[3],
             c[4], c[5]);
    TEST(!strcmp(line, expected));
    unsigned sum = 0;
    for (unsigned j = 0; j < AOS_LINK_POINTS; j++)
      sum += reference[map][j];
    snprintf(expected, sizeof(expected),
             "{\"step\":%u,\"points\":%u,\"sum\":%u,\"verified\":true}\n", map,
             AOS_LINK_POINTS, sum);
    TEST(fgets(line, sizeof(line), f) && !strcmp(line, expected));
  }
  TEST(map == maps && !ferror(f) && !fclose(f));
}
#ifdef CM5_ETHERNET
#include "test_tile_capture.h"
#endif
#if defined(CM5_CHECK_BUDGET) && defined(CM5_AUTH)
static int startup_refusal;

static void verify_uart_abort(unsigned provisioned) {
  TEST(access("root.log", F_OK) == -1 && errno == ENOENT);
  for (unsigned i = 0; i < N; ++i) {
    char path[64];
    snprintf(path, sizeof(path), "worker-%u.log", i);
    TEST(access(path, F_OK) == -1 && errno == ENOENT);
    snprintf(path, sizeof(path), "public-%u.bin", i);
    if (i < provisioned) {
      struct stat st;
      TEST(!stat(path, &st) && st.st_size == sizeof(struct link_public));
    } else {
      TEST(access(path, F_OK) == -1 && errno == ENOENT);
    }
    snprintf(path, sizeof(path), "board-%u.log", i);
    TEST(matches(path, "CM5_BOOTSTRAP") == 1);
    TEST(!matches(path, "[child-spawn-parent] FAIL") && !matches(path, AOS_LINK_RESULT));
    verify_tile_budget(path, 0, 0, 0, i >= provisioned);
    FILE *wire = capture_stream(i);
    TEST(fgetc(wire) == EOF && feof(wire) && !ferror(wire) && !fclose(wire));
  }
}

static void verify_startup_refusal(void) {
  TEST(access("root.log", F_OK) == -1 && errno == ENOENT);
  for (unsigned i = 0; i < N; ++i) {
    char name[64];
    snprintf(name, sizeof(name), "public-%u.bin", i);
    TEST(access(name, F_OK) == -1 && errno == ENOENT);
    snprintf(name, sizeof(name), "worker-%u.log", i);
    TEST(access(name, F_OK) == -1 && errno == ENOENT);
    snprintf(name, sizeof(name), "board-%u.log", i);
    TEST(!matches(name, AOS_LINK_READY) && !matches(name, AOS_LINK_RESULT));
    TEST(matches(name, "CM5_BOOTSTRAP") == (i != 2));
    TEST(matches(name, "[child-spawn-parent] FAIL") == (i == 2));
    verify_tile_budget(name, 0, 0, i == 2, 1);
    if (i == 2) require_terminal(name, BUDGET_FAILURE "\n");
    FILE *wire = capture_stream(i);
    TEST(fgetc(wire) == EOF && feof(wire) && !ferror(wire) && !fclose(wire));
  }
}
#endif
static void build_reference(void) {
  for (unsigned i = 0; i < AOS_LINK_POINTS; i++)
    reference[0][i] = (i * 73 + i / 11) % 251;
  for (unsigned m = 1; m <= AOS_LINK_MAPS; m++) {
    unsigned *prev = reference[m - 1];
    for (unsigned i = 0; i < AOS_LINK_POINTS; i++)
      reference[m][i] = (prev[i ? i - 1 : AOS_LINK_POINTS - 1] + 2 * prev[i] +
                         prev[(i + 1) % AOS_LINK_POINTS]) /
                        4;
  }
}

#ifdef CM5_RANGE_PROBE
// Historical failing run. The old gateway forwarded the bad tile,
// so the coordinator had to stop before publishing the fifth map.
static void verify_before_value(void) {
  build_reference();
  wrong = 1;
  FILE *wire = capture_open(2);
  FILE *log = fopen("worker-2.log", "r");
  TEST(log);
  unsigned seq = 0, bad = 0;
  char line[256];
  while (fgets(line, sizeof(line), log)) {
    if (strncmp(line, "completed ", 10))
      continue;
    unsigned map, off, n;
    char end;
    TEST(!bad && sscanf(line, "completed 2 %u %u %u 0%c", &map, &off, &n,
                        &end) == 4 && end == '\n');
    TEST(map && map <= 5 && off < AOS_LINK_POINTS && !(off % AOS_LINK_WORDS));
    TEST(n == (off + AOS_LINK_WORDS > AOS_LINK_POINTS ? AOS_LINK_WORDS - 1
                                                      : AOS_LINK_WORDS));
    capture_tile(wire, ++seq, map, off, n);
    bad = map == 5 && off == 192;
  }
  TEST(bad && !ferror(log) && !fclose(log));
  capture_close(wire, seq, 1);
  TEST(matches("root.log", "invalid result slot 2 map 5 offset 192 attempt 0") == 1);
  TEST(matches("root.log", "\"verified\":true") == 4);
  TEST(!matches("root.log", "\"maps\":6"));
  puts("{\"forwarded_wrong_value\":true,\"verified_maps\":4}");
}

// Fault image only. Check both signatures and the exact nonzero byte.
// The first transport replay precedes body validation, as in pair().
static void verify_dirty_response(void) {
  FILE *wire = capture_stream(0);
  struct aos_link_request req = {AOS_LINK_MAGIC, 0, 1, 0, 1, {0}};
  struct aos_link_response rep = {AOS_LINK_MAGIC, AOS_LINK_REJECT, 0, 1, 0, 1, {0}};
  rep.output[AOS_LINK_WORDS - 1] = 1;
  verify_challenges(wire, 0, &req);
  packet(wire, aos_to_board, &req, sizeof(req));
  packet(wire, aos_from_nic, &rep, sizeof(rep));
  packet(wire, aos_to_board, &req, sizeof(req));
  capture_close(wire, 0, 1);
  TEST(!aos_link_output_valid(&rep));
  TEST(matches("worker-0.log", "aos_link_output_valid") == 1);
  TEST(matches("board-0.log", AOS_LINK_DENIED) == 1);
  TEST(!matches("board-0.log", AOS_LINK_RESULT));
  puts("{\"signed_dirty_response_rejected\":true}");
}

// Historical failure only. The one active word contains three zero
// samples. The second word should have prevented execution altogether.
static void verify_before_padding(void) {
  FILE *wire = capture_prefix(0);
  struct aos_link_request req = {AOS_LINK_MAGIC, 1, 1, 0, 1, {0, 1}};
  struct aos_link_response rep = {AOS_LINK_MAGIC, AOS_LINK_OK, 1, 1, 0, 1, {0}};
  TEST(!aos_link_input_valid(&req));
  packet(wire, aos_to_board, &req, sizeof(req));
  packet(wire, aos_from_nic, &rep, sizeof(rep));
  capture_close(wire, 1, 1);
  TEST(matches("board-0.log", AOS_LINK_RESULT "1 1 0 00") == 1);
  puts("{\"previous_image_accepted_padding\":true}");
}

// Historical failure only. Require both signed results and no later
// frames on board zero. Never use this reader for an acceptance run.
static void verify_before_overlap(void) {
  build_reference();
  FILE *wire = capture_open(0);
  struct aos_link_request req = {AOS_LINK_MAGIC, 1, 1, 0, AOS_LINK_WORDS, {0}};
  const unsigned *v = reference[0];
  for (unsigned i = 0; i < req.count; ++i)
    req.input[i] = v[i ? i - 1 : AOS_LINK_POINTS - 1] | v[i] << 8 |
                   v[i + 1] << 16;
  pair(wire, &req, AOS_LINK_OK);
  pair(wire, &req, AOS_LINK_REJECT);
  req.sequence++;
  pair(wire, &req, AOS_LINK_OK);
  capture_close(wire, 2, 1);
  TEST(matches("board-0.log", AOS_LINK_RESULT "1 1 0 ") == 1);
  TEST(matches("board-0.log", AOS_LINK_RESULT "2 1 0 ") == 1);
  puts("{\"previous_image_accepted_duplicate\":true}");
}
#endif

#ifdef CM5_NATIVE_LIMIT_TEST
static void limit_line(FILE *f, const char *expected) {
  char *line = NULL;
  size_t size = 0;
  ssize_t n = getline(&line, &size, f);
  TEST(n > 0 && (size_t)n == strlen(expected) + 1 &&
       line[n - 1] == '\n' && !memcmp(line, expected, n - 1));
  free(line);
}

static void verify_limits(int exact) {
  build_reference();
  if (exact) {
    TEST(matches("root.log", "CM5_LIMIT mutated ") == 1);
    TEST(matches("root.log", "CM5_LIMIT mutated word 95 value 15640157\n") == 1);
  } else {
    TEST(!matches("root.log", "CM5_LIMIT mutated "));
  }
  const char *denial[N] = {
      "rejected policy outside workload map 7",
      "rejected request workload range", "rejected request workload range",
      "rejected request workload profile", "rejected request workload profile",
      "rejected request workload input"};
  const char epoch[] = "{\"started_epoch\":\"11111111111111111111111111111111\"}";
  TEST(matches("root.log", epoch) == 1 &&
       matches("root.log", "CM5_POLICY ready 1 1 6") == 1 &&
       matches("root.log", "CM5_POLICY") == 1 &&
       matches("root.log", "CM5_LIMIT denied ") == N &&
       !matches("root.log", "\"map\":"));
  for (unsigned i = 0; i < N; ++i) {
    char log[32], serial[32], line[64];
    snprintf(log, sizeof(log), "worker-%u.log", i);
    snprintf(serial, sizeof(serial), "board-%u.log", i);
    snprintf(line, sizeof(line), "CM5_LIMIT denied %u", i);
    TEST(matches("root.log", line) == 1);
    snprintf(line, sizeof(line), "CM5_POLICY applied 1 1 %u", i);
    FILE *worker_log = fopen(log, "r");
    TEST(worker_log);
    limit_line(worker_log, "CM5_STATE restored local 1 received 1");
    limit_line(worker_log, epoch);
    limit_line(worker_log, "bad reply denied");
    limit_line(worker_log, line);
    limit_line(worker_log, denial[i]);
    TEST(fgetc(worker_log) == EOF && feof(worker_log) && !ferror(worker_log));
    TEST(!fclose(worker_log));
    TEST(matches(serial, AOS_LINK_READY) == 1 &&
         matches(serial, AOS_LINK_DENIED) == 2 &&
         !matches(serial, AOS_LINK_RESULT) && !matches(serial, AOS_LINK_DONE) &&
         !matches(serial, "[child-spawn-parent] FAIL"));
    // Only readiness challenges and their signed refusals may be present.
    capture_close(capture_open(i), 0, 1);
  }
  puts("{\"boards\":6,\"rejections\":6,\"native_executions\":0,\"passed\":true}");
}
#endif

#ifndef CM5_ETHERNET
/* The board and gateway each record the same UART payload. Require a
 * complete line in sequence, including the deliberately corrupt byte. */
static void uart_result(FILE *f, const char *expected) {
  char *line = NULL;
  size_t cap = 0;
  ssize_t n;
  while ((n = getline(&line, &cap, f)) >= 0) {
    TEST(n && n <= 2048 && line[n - 1] == '\n' && !memchr(line, 0, n));
    if (strncmp(line, AOS_LINK_RESULT, sizeof(AOS_LINK_RESULT) - 1))
      continue;
    line[--n] = 0;
    if (n && line[n - 1] == '\r')
      line[--n] = 0;
    TEST(expected && !strcmp(line, expected));
    free(line);
    return;
  }
  TEST(!expected && feof(f) && !ferror(f));
  free(line);
}
#endif

static void verify(void) {
#if defined(CM5_CHECK_BUDGET) && defined(CM5_AUTH)
  if (startup_refusal) {
    verify_startup_refusal();
    return;
  }
#endif
  build_reference();
  unsigned seen[AOS_LINK_MAPS][TILES] = {0}, retries = 0;
  if (restored) {
    for (unsigned m = 0; m < AOS_LINK_MAPS; m++) {
      unsigned saved = m + 1 < cut_map ? TILES : m + 1 == cut_map ? cut_after : 0;
      char record[96];
      snprintf(record, sizeof(record),
               "{\"resume\":%u,\"restored\":%u,\"pending\":%u}", m + 1,
               saved, TILES - saved);
      TEST(matches("root.log", record) == 1);
      for (unsigned t = 0; t < TILES; t++)
        seen[m][t] = m + 1 < cut_map ||
                     (m + 1 == cut_map && (restored & (1u << t)));
    }
  }
  unsigned credit[AOS_LINK_MAPS][N] = {0}, discarded = 0;
  TEST(matches("root.log", "joined ") == N);
  TEST(matches("root.log", "\"verified\":true") == AOS_LINK_MAPS);
  TEST(matches("root.log", "\"maps\":6,\"status\":0") == 1);
  if (confirm) {
    char report[96];
    unsigned missing = unconfirmed_slots();
    snprintf(report, sizeof(report),
             "\"finish_confirmed\":%u,\"finish_unconfirmed\":%u}",
             ((1u << N) - 1) ^ missing, missing);
    TEST(matches("root.log", report) == 1);
  }
  TEST(matches("root.log", "lost ") == (unsigned)loss);
  if (finish_probe)
    TEST(matches("root.log", "CM5_POLICY ready ") == AOS_LINK_MAPS);
  if (loss)
    TEST(matches("root.log", "lost 2 map 5 offset 192") == 1);
  for (unsigned i = 0; i < N; i++) {
    unsigned prior_maps = prefix_for(i);
    int parked = prior_maps == AOS_LINK_MAPS;
    char log[64], serial[64], done[64];
    snprintf(log, sizeof(log), "worker-%u.log", i);
    snprintf(serial, sizeof(serial), "board-%u.log", i);
    TEST(matches(serial, "agentOS boot complete") == 1);
    TEST(matches(serial, AOS_LINK_READY) == 1);
    int denied = withdraw && !i && !stop_ack && !archive_end;
    if (finish_probe) {
      const char *reason = stop_ack || archive_end
          ? "revocation policy denied before send"
          : stop_end ? "revocation policy denied before terminal dispatch"
                     : "revocation policy denied before finish";
      TEST(matches(log, pause_marker()) == !i);
      TEST(matches(log, "revocation policy denied before ") ==
           (unsigned)(withdraw && !i));
      if (withdraw && !i) {
        char suffix[160];
        int n = snprintf(suffix, sizeof(suffix), "%s\n%s\n", pause_marker(), reason);
        TEST(n > 0 && (size_t)n < sizeof(suffix));
        require_terminal(log, suffix);
      }
    }
#ifdef CM5_RANGE_PROBE
    unsigned attempted = parked && retire_parked();
    unsigned revoked = retire_withdraw && !i;
    unsigned retired = attempted && !revoked;
    unsigned dirty = attempted && !pinned_gateway;
    TEST(matches(serial, AOS_LINK_DENIED) == (parked ? 3u + dirty : 4u));
    TEST(matches(serial, "CM5_PARK_RETIRED") == retired);
    TEST(matches(log, "dirty retirement denied") == dirty);
    TEST(matches(log, retire_marker()) == revoked);
    TEST(matches(log, signed_retire ? "revocation policy denied before terminal dispatch"
                                    : "revocation policy denied before retirement") == revoked);
    if (revoked && signed_retire)
      require_terminal(log, "gateway paused after signing RETIRE\n"
                            "revocation policy denied before terminal dispatch\n");
    TEST(matches(log, "parked session retired") == retired);
    TEST(matches(log, "overlap denied") == (unsigned)(!padding && !parked));
    TEST(matches(log, "tile padding denied") == (unsigned)padding);
    TEST(matches(log, "end padding denied") == (unsigned)padding);
#else
    TEST(matches(serial, AOS_LINK_DENIED) == 3);
#endif
#ifdef CM5_ETHERNET
    FILE *wire = capture_open(i);
    TEST(matches(serial, "CM5_DROP") == 2);
#ifdef CM5_AUTH
    TEST(matches(serial, "CM5_UNAUTHENTICATED") == 5u + loss);
    TEST(matches(log, "bad reply denied") == 1);
    TEST(matches(log, "paused signed tile 2 5 192") == (pause_dispatch() && i == 2));
    TEST(matches(log, "slot 2 map 5 offset 192 expired before board dispatch") ==
         (dispatch_expired && i == 2));
    TEST(matches(log, "revocation policy denied before board dispatch") ==
         (dispatch_withdraw && i == 2));
    if (pause_dispatch() && i == 2)
      require_terminal(log, dispatch_withdraw
          ? "paused signed tile 2 5 192\n"
            "revocation policy denied before board dispatch\n"
          : "paused signed tile 2 5 192\n"
            "slot 2 map 5 offset 192 expired before board dispatch\n");
    TEST(matches(log, "parked work denied") == (unsigned)parked);
    TEST(matches(log, "parked finish denied") == (unsigned)parked);
    int early_end = prior_maps == AOS_LINK_MAPS - 1 && i == 5;
    TEST(matches(log, "early finish denied") == (unsigned)early_end);
    TEST(matches(log, "wrong initial map denied") ==
         (prior_maps != 0 && !early_end && !parked));
#endif
    TEST(matches(serial, "ATTACH client=2 vmm_slot=2") == 1);
    TEST(matches(serial, "RX delivered from net_pd") == 1);
#endif
    TEST(matches(log, "replay denied") == (unsigned)!parked);
    if (requests) {
      char receipt[64];
      snprintf(receipt, sizeof(receipt), "header rejected slot %u", i);
      TEST(matches("root.log", receipt) == 1);
      const char *reason = i < 2   ? "overlap"
                           : i < 5 ? "board bounds"
                                   : "finish";
      snprintf(receipt, sizeof(receipt), "rejected request %s", reason);
      TEST(matches(log, receipt) == 1 &&
           matches(log, "rejected request ") == 1);
    }
    unsigned failed = child_fault && i == 2;
    TEST(matches(serial, "[child-spawn-parent] FAIL") == failed);
    TEST(matches(serial, "CM5_FAILED_TILE_REVOKED") == (failed && !silent_replay));
    TEST(matches(log, "failed child ") == (failed && !silent_replay));
    TEST(matches(serial, "CM5_TIMEOUT_REAPED") == (failed && stalled));
    if (failed) {
      if (stalled) {
        static const char prefix[] = "CM5_TIMEOUT_REAPED ";
        FILE *f = fopen(serial, "r");
        char line[2048], suffix[160];
        TEST(f);
        do {
          TEST(fgets(line, sizeof(line), f));
        } while (strncmp(line, prefix, sizeof(prefix) - 1));
        unsigned long ticks = strtoul(line + sizeof(prefix) - 1, NULL, 10);
        TEST(!fclose(f) && ticks >= 125000000 && ticks <= 187500000);
        snprintf(suffix, sizeof(suffix), "CM5_TIMEOUT_REAPED %lu\n"
                 "CM5_FAILED_TILE_REVOKED\n[child-spawn-parent] FAIL tile timeout\n", ticks);
        require_terminal(serial, suffix);
      } else if (response_fault) {
        char suffix[160];
        int n = snprintf(suffix, sizeof(suffix), "CM5_FAILED_TILE_REVOKED\n%s\n",
                         response_fault);
        TEST(n > 0 && (size_t)n < sizeof(suffix));
        require_terminal(serial, suffix);
      } else {
        require_terminal(serial, silent_replay ? "[child-spawn-parent] FAIL tile payload\n"
                                               : "CM5_FAILED_TILE_REVOKED\n"
                                                 "[child-spawn-parent] FAIL tile payload\n");
      }
      if (!silent_replay)
        require_terminal(log, "failed child 2 5 192 96\n");
      TEST(!matches(serial, AOS_LINK_DONE));
    }
    TEST(matches(log, "rejected result ") == (unsigned)(wrong && i == 2));
#ifndef CM5_ETHERNET
    FILE *uart = fopen(serial, "r"), *echo = fopen(log, "r");
    TEST(uart && echo);
#endif
    FILE *f = fopen(log, "r");
    TEST(f);
    unsigned maps[AOS_LINK_MAPS] = {0}, total = 0, authorized = 0;
    char line[2048];
    if (bound_workers) {
      TEST(fgets(line, sizeof(line), f) &&
           !strcmp(line, "CM5_STATE restored local 1 received 1\n"));
      TEST(fgets(line, sizeof(line), f) &&
           !strcmp(line, "{\"started_epoch\":\"11111111111111111111111111111111\"}\n"));
    }
    while (fgets(line, sizeof(line), f)) {
      if ((bound_workers || finish_probe) && !strncmp(line, "CM5_POLICY", 10)) {
        char expected[80];
        TEST(authorized < AOS_LINK_MAPS);
        snprintf(expected, sizeof(expected), "CM5_POLICY applied %u 1 %u\n",
                 ++authorized, i);
        TEST(!strcmp(line, expected));
        continue;
      }
      if (bound_workers)
        TEST(!strstr(line, "started_epoch") && !strstr(line, "CM5_STATE"));
      int rejected = !strncmp(line, "rejected result ", 16);
      int orphan = rejected || !strncmp(line, "uncredited ", 11);
      if (!orphan && strncmp(line, "completed ", 10))
        continue;
      unsigned slot, map, off, n, retry = 0;
      char end;
      if (rejected) {
        TEST(wrong && i == 2 && !strcmp(line, "rejected result 2 5 192 96\n"));
        TEST(fgetc(f) == EOF && feof(f) && !ferror(f));
        TEST(sscanf(line + 16, "%u %u %u %u", &slot, &map, &off, &n) == 4);
      } else {
        TEST(sscanf(line + (orphan ? 11 : 10), "%u %u %u %u %u%c", &slot, &map,
                    &off, &n, &retry, &end) == 6 && end == '\n');
      }
      TEST(slot == i && map >= 1 && map <= AOS_LINK_MAPS &&
           off < AOS_LINK_POINTS);
      TEST(!(bound_workers || finish_probe) || authorized == map);
      TEST(!(off % AOS_LINK_WORDS) &&
           n == (off + AOS_LINK_WORDS > AOS_LINK_POINTS ? AOS_LINK_POINTS - off
                                                        : AOS_LINK_WORDS));
      if (orphan) {
        TEST((unacked || rejected) && i == 2 && map == 5 && off == 192 && !retry &&
             !discarded);
        discarded++;
      } else {
        TEST(!seen[map - 1][off / AOS_LINK_WORDS]++);
        TEST(retry == (unsigned)(loss && map == 5 && off == 192));
        retries += retry;
        maps[map - 1]++;
        credit[map - 1][i]++;
      }
      char expected[256];
      int used = snprintf(expected, sizeof(expected),
                          AOS_LINK_RESULT "%u %u %u ", ++total, map, off);
      TEST(used > 0 && used + n * 2 < sizeof(expected));
      for (unsigned k = 0; k < n; k++, used += 2)
        TEST(snprintf(expected + used, 3, "%02x", reference[map][off + k]) ==
             2);
#ifdef CM5_ETHERNET
      TEST(matches(serial, expected) == 1);
      capture_tile(wire, total, map, off, n);
#else
      if (rejected)
        TEST(snprintf(expected + used - 2, 3, "%02x",
                      reference[map][off + n - 1] ^ 1u) == 2);
      uart_result(uart, expected);
      uart_result(echo, expected);
#endif
    }
    fclose(f);
#ifndef CM5_ETHERNET
    uart_result(uart, NULL);
    uart_result(echo, NULL);
    TEST(!fclose(uart) && !fclose(echo));
#endif
    TEST(!(bound_workers || finish_probe) || authorized == AOS_LINK_MAPS);
    int dead = loss && i == 2;
    for (unsigned j = 0; j < AOS_LINK_MAPS; j++)
      TEST((maps[j] != 0) == (j >= prior_maps && (!dead || j < 4)));
    TEST(matches(serial, AOS_LINK_RESULT) == total);
#ifdef CM5_CHECK_BUDGET
    verify_tile_budget(serial, total, failed, failed && response_fault &&
                       !strcmp(response_fault, BUDGET_FAILURE), 0);
#endif
    snprintf(done, sizeof(done), AOS_LINK_DONE "%u", total);
    unsigned finished = !(dead || requests || parked || denied);
    TEST(matches(serial, done) == finished);
    TEST(matches(serial, AOS_LINK_DONE) == finished);
#ifdef CM5_NET_PROBE
    TEST(!dead);
    verify_fault(serial, done);
#endif
#ifdef CM5_ETHERNET
    if (failed) {
      // Only the archived timeout experiment left this request unanswered.
      struct aos_link_request req = {AOS_LINK_MAGIC, total + 1, 5, 192,
                                     AOS_LINK_WORDS, {0}};
      pack_reference(&req);
      if (silent_replay)
        packet(wire, aos_to_board, &req, sizeof(req));
      else
        pair(wire, &req, AOS_LINK_FAILED);
    }
    capture_close(wire, total, dead || requests || denied);
#endif
  }
  TEST(retries == (unsigned)loss);
  TEST(discarded == (unsigned)(unacked || wrong));
  verify_credit(credit, AOS_LINK_MAPS);
  for (unsigned m = 0; m < AOS_LINK_MAPS; m++)
    for (unsigned t = 0; t < TILES; t++)
      TEST(seen[m][t] == 1);
}
static long long monotonic_ms(void) {
  struct timespec ts;
  TEST(!clock_gettime(CLOCK_MONOTONIC, &ts));
  return (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}
static void select_case(const char *name) {
#ifdef CM5_AUTH
  stop_end = !strcmp(name, "confirm-end") || !strcmp(name, "confirm-end-denied");
  stop_ack = !strcmp(name, "confirm-ack") || !strcmp(name, "confirm-ack-denied");
  confirm = stop_end || stop_ack || !strcmp(name, "confirm-denied") ||
            !strcmp(name, "confirm-current");
  withdraw = !strcmp(name, "finish-denied") || !strcmp(name, "confirm-denied") ||
             !strcmp(name, "confirm-end-denied") || !strcmp(name, "confirm-ack-denied");
  finish_probe = confirm || withdraw || !strcmp(name, "finish-current");
  unacked = !strcmp(name, "unacked");
  dispatch_withdraw = !strcmp(name, "dispatch-denied");
  dispatch_expired = !strcmp(name, "dispatch-expired");
  requests = !strcmp(name, "requests");
#ifdef CM5_RANGE_PROBE
  padding = !strcmp(name, "padding");
  wrong = !strcmp(name, "wrong");
  stalled = !strcmp(name, "stalled");
  static const struct {
    const char *name, *reason;
  } faults[] = {
      {"early", "[child-spawn-parent] FAIL probe1-magic"},
      {"address", "[child-spawn-parent] FAIL probe1-paddr-mismatch"},
      {"pattern0", "[child-spawn-parent] FAIL probe1-pattern"},
      {"pattern1", "[child-spawn-parent] FAIL probe1-pattern"},
      {"stale", "[child-spawn-parent] FAIL generation"},
#ifdef CM5_CHECK_BUDGET
      {"excess", BUDGET_FAILURE},
      {"startup", BUDGET_FAILURE},
#endif
  };
  response_fault = NULL;
  for (size_t i = 0; i < sizeof(faults) / sizeof(faults[0]); ++i)
    if (!strcmp(name, faults[i].name))
      response_fault = faults[i].reason;
  child_fault = response_fault || stalled || !strcmp(name, "child");
#ifdef CM5_CHECK_BUDGET
  startup_refusal = !strcmp(name, "startup");
#endif
#endif
#endif
#ifndef CM5_ETHERNET
  wrong = !strcmp(name, "wrong");
#endif
  loss = wrong || child_fault || unacked || pause_dispatch() || !strcmp(name, "loss");
  TEST(loss || requests || padding || finish_probe || !strcmp(name, "normal") ||
       (interrupt_job && !strcmp(name, "interrupt")) ||
       (resume_job && !strcmp(name, "resume")));
}
// A grant must be consumed by the actual coordinator, before the
// launcher starts QEMU or creates a board signing key.
static void coordinator(const char *grant) {
  char ca[256];
  TEST(snprintf(ca, sizeof(ca), "%s/coordinator", keys) < (int)sizeof(ca));
  char *server[] = {"../gateway", "coordinator", "127.0.0.1", "0",
                    ca,           "software",    "-",         NULL};
  if (pinned_gateway) {
    server[0] = "../coordinator-cut";
    TEST(!setenv("CM5_WORKER_DIGESTS", "../pinned-workers", 1));
  }
#ifdef CM5_NATIVE_LIMIT_TEST
  TEST(grant && !setenv("CM5_WORKER_DIGESTS", "../worker-pins", 1));
  server[0] = "../limit-coordinator";
#endif
  if (requests)
    TEST(!setenv("CM5_TEST_HEADERS", "1", 1));
  if (grant) {
    if (!resume_job)
      TEST(!mkdir("job", 0700) && !mkdir("policy", 0700));
    TEST(!setenv("CM5_CHECKPOINT", "job", 1) &&
         !setenv("CM5_CHECKPOINT_JOB", resume_job ? resume_job : "new", 1) &&
         !setenv("CM5_CRL_STATE", "policy", 1) &&
         !setenv("CM5_PERMIT_DIR", grant, 1));
  }
  if (interrupt_job) {
    char map[32];
    snprintf(map, sizeof(map), "%u/%u", cut_map, cut_after);
    TEST(!setenv("CM5_KILL_AFTER_SAVE", map, 1));
  }
  root = start("root.log", server, -1);
  unsetenv("CM5_WORKER_DIGESTS");
  unsetenv("CM5_KILL_AFTER_SAVE");
  unsetenv("CM5_TEST_HEADERS");
  unsetenv("CM5_CHECKPOINT");
  unsetenv("CM5_CHECKPOINT_JOB");
  unsetenv("CM5_CRL_STATE");
  unsetenv("CM5_PERMIT_DIR");
  for (int j = 0; j < 1500 && !matches("root.log", "\"port\":"); j++) {
    int status;
    pid_t done = waitpid(root, &status, WNOHANG);
    if (done == root) {
      root = 0;
      TEST(grant && WIFEXITED(status) && WEXITSTATUS(status) == 2 &&
           (matches("root.log", "rejected unconfirmed quorum start") == 1 ||
            (pinned_gateway && matches("root.log", "pinned list selector required") == 1)));
      exit(2);
    }
    TEST(!done);
    usleep(10000);
  }
  FILE *f = fopen("root.log", "r");
  char line[128], epoch[33], extra;
  TEST(f);
  if (grant)
    TEST(fgets(line, sizeof(line), f) &&
         sscanf(line, "{\"started_epoch\":\"%32[0-9a-f]\"}%c", epoch, &extra) ==
             2 &&
         strlen(epoch) == 32 && extra == '\n');
  TEST(fgets(line, sizeof(line), f) &&
       sscanf(line, "{\"port\":%5[0-9]}%c", port, &extra) == 2 &&
       extra == '\n');
  fclose(f);
}
#ifdef CM5_NATIVE_RESTART_TEST
static void saved_tile(FILE *wire, unsigned seq, unsigned map, unsigned off,
                       unsigned count) {
  capture_tile(wire, seq, map, off, count);
  // The coordinator separately checks the job-bound checkpoint digest.
  char path[64];
  snprintf(path, sizeof(path), "job/map-%u-offset-%u.tile", map, off);
  FILE *file = fopen(path, "rb");
  uint8_t digest[32];
  uint32_t words[AOS_LINK_WORDS];
  TEST(file && fread(digest, sizeof(digest), 1, file) == 1 &&
       fread(words, sizeof(*words), count, file) == count && fgetc(file) == EOF &&
       feof(file) && !ferror(file) && !fclose(file));
  TEST(!memcmp(words, reference[map] + off, count * sizeof(*words)));
}

// The board prefix belongs to the preceding cut, even if the new
// coordinator advances through several complete maps before it dies.
static void next_cut(const char *text) {
  prior_map = cut_map;
  if (text[0] && text[1] == '/') {
    TEST(*text > '0' + (int)cut_map && *text <= '0' + AOS_LINK_MAPS);
    cut_map = *text - '0';
    text += 2;
  }
  unsigned next = save_count(text);
  TEST(next && (cut_map > prior_map || next > cut_after));
  cut_after = next;
}

// One outstanding request per worker. Its last signed response can be
// in flight at the cut. Never count that response without a saved file.
static void saved_prefix(unsigned mask) {
  unsigned seen[AOS_LINK_MAPS][TILES] = {0};
  unsigned credit[AOS_LINK_MAPS][N] = {0};
  build_reference();
  if (wrong) {
    TEST(cut_map == 5 && cut_after == TILES && !restored);
    TEST(matches("root.log", "lost ") == 1 &&
         matches("root.log", "lost 2 map 5 offset 192") == 1);
    TEST(matches("root.log", "policy distribution denied map 6 missing slot 2") == 1);
    TEST(!matches("root.log", "\"maps\":") && !matches("root.log", "CM5_POLICY ready 6"));
  }
  if (restored) {
    unsigned n = __builtin_popcount(restored);
    if (prior_map == cut_map)
      TEST((mask & restored) == restored && mask != restored);
    for (unsigned m = 1; m <= cut_map; m++) {
      unsigned saved = m < prior_map ? TILES : m == prior_map ? n : 0;
      char record[96];
      snprintf(record, sizeof(record),
               "{\"resume\":%u,\"restored\":%u,\"pending\":%u}", m, saved,
               TILES - saved);
      TEST(matches("root.log", record) == 1);
    }
    // Only the preceding epoch's signed replay can credit these ranges.
    for (unsigned m = 0; m < prior_map; m++)
      for (unsigned t = 0; t < TILES; t++)
        seen[m][t] = m + 1 < prior_map || (restored & (1u << t));
  }
  for (unsigned i = 0; i < N; i++) {
    if (cut_map == 1 && cut_after == 1 && !(mask & (1u << i)))
      continue;
    FILE *wire = capture_open(i);
    unsigned seq = 1;
    {
      char path[64], line[256];
      snprintf(path, sizeof(path), "worker-%u.log", i);
      FILE *log = fopen(path, "r");
      TEST(log);
      if (wrong) {
        TEST(matches(path, "rejected result ") == (unsigned)(i == 2));
        TEST(matches(path, "CM5_POLICY applied ") == 5);
      }
      while (fgets(line, sizeof(line), log)) {
        if (wrong && !strncmp(line, "rejected result ", 16)) {
          TEST(i == 2 && !strcmp(line, "rejected result 2 5 192 96\n"));
          TEST(fgetc(log) == EOF && feof(log));
          // Verify the signed wrong byte, but only the retry may supply
          // the durable file or contribute to the coordinator's credit.
          capture_tile(wire, seq++, 5, 192, 96);
          break;
        }
        if (strncmp(line, "completed ", 10))
          continue;
        unsigned worker, map, off, count, retry;
        char end;
        TEST(sscanf(line, "completed %u %u %u %u %u%c", &worker, &map, &off,
                    &count, &retry, &end) == 6 && end == '\n' && worker == i &&
             map && map <= cut_map);
        TEST(retry == (unsigned)(wrong && map == 5 && off == 192));
        TEST(!wrong || i != 2 || map < 5);
        TEST(off < AOS_LINK_POINTS && !(off % AOS_LINK_WORDS) &&
             count == (off + AOS_LINK_WORDS > AOS_LINK_POINTS
                           ? AOS_LINK_POINTS - off : AOS_LINK_WORDS));
        if (map == cut_map && !(mask & (1u << (off / AOS_LINK_WORDS))))
          break;
        TEST(!seen[map - 1][off / AOS_LINK_WORDS]++);
        credit[map - 1][i]++;
        saved_tile(wire, seq++, map, off, count);
      }
      TEST(!ferror(log) && !fclose(log));
    }
    if (wrong)
      TEST(fgetc(wire) == EOF && feof(wire) && !ferror(wire));
    if (gap_case() && i == 2) {
      TEST(!(mask & (1u << 2)));
      TEST(matches("worker-2.log", "uncredited 2 5 192 96 0") == 1);
      capture_tile(wire, seq, 5, 192, 96);
      TEST(fgetc(wire) == EOF && feof(wire) && !ferror(wire));
    }
    TEST(!fclose(wire));
  }
  if (wrong)
    verify_credit(credit, cut_map);
  for (unsigned m = 0; m + 1 < cut_map; m++)
    for (unsigned t = 0; t < TILES; t++)
      TEST(seen[m][t] == 1);
  for (unsigned t = 0; t < TILES; ++t)
    TEST(seen[cut_map - 1][t] == ((mask >> t) & 1u));
}

static unsigned saved_mask(const char *text) {
  // The original captures name the slot of the sole durable tile.
  if (strlen(text) == 1 && *text >= '0' && *text < '0' + N) {
    TEST(cut_after == 1);
    return 1u << (*text - '0');
  }
  TEST(strlen(text) == 7 && *text == 'x' &&
       strspn(text + 1, "0123456789abcdef") == 6);
  unsigned mask = strtoul(text + 1, NULL, 16);
  TEST((unsigned)__builtin_popcount(mask) == cut_after);
  return mask;
}
#endif

int main(int argc, char **argv) {
#if defined(CM5_CHECK_BUDGET) && defined(CM5_AUTH)
  if (argc == 3 && !strcmp(argv[1], "--verify-uart-abort")) {
    TEST(!strcmp(argv[2], "none") || !strcmp(argv[2], "partial"));
    verify_uart_abort(!strcmp(argv[2], "partial") ? 2 : 0);
    return 0;
  }
#endif
#ifdef CM5_NATIVE_RESTART_TEST
  confirm = getenv("CM5_TEST_CONFIRM") != NULL;
  pinned_gateway = getenv("CM5_TEST_PINNED") != NULL;
  TEST(!pinned_gateway || confirm);
  retire_withdraw = getenv("CM5_TEST_RETIRE_WITHDRAW") != NULL;
  signed_retire = retire_withdraw && !strcmp(getenv("CM5_TEST_RETIRE_WITHDRAW"), "signed");
  TEST(!retire_withdraw || signed_retire || !strcmp(getenv("CM5_TEST_RETIRE_WITHDRAW"), "1"));
  TEST(!retire_withdraw || confirm);
  const char *map = getenv("CM5_RESTART_MAP");
  if (map) {
    TEST(strlen(map) == 1 && *map >= '1' && *map <= '0' + AOS_LINK_MAPS);
    cut_map = *map - '0';
  }
  const char *after = getenv("CM5_RESTART_AFTER");
  if (after) {
    cut_after = save_count(after);
    TEST(cut_after);
  }
  if (argc == 5 && !strcmp(argv[1], "--continued")) {
    restored = saved_mask(argv[2]);
    next_cut(argv[3]);
    saved_prefix(saved_mask(argv[4]));
    return 0;
  }
  if (argc == 3 && !strcmp(argv[1], "--barrier")) {
    wrong = 1;
    saved_prefix(saved_mask(argv[2]));
    return 0;
  }
  if (argc == 3 &&
      (!strcmp(argv[1], "--saved") || !strcmp(argv[1], "--resumed"))) {
    unsigned mask = saved_mask(argv[2]);
    if (!strcmp(argv[1], "--saved")) {
      saved_prefix(mask);
    } else {
      restored = mask;
      verify();
    }
    return 0;
  }
#endif
#ifdef CM5_RANGE_PROBE
  if (argc == 2 && !strcmp(argv[1], "--verify-before-end")) {
    // This archived gateway sent END despite withdrawal. Require both
    // signed frames and the subsequent refusal at TLS send.
    archive_end = 1;
    select_case("confirm-end-denied");
    verify();
    return 0;
  }
  if (argc == 2 && !strcmp(argv[1], "--verify-before-value")) {
    verify_before_value();
    return 0;
  }
  if (argc == 2 && !strcmp(argv[1], "--verify-dirty-response")) {
    verify_dirty_response();
    return 0;
  }
  if (argc == 2 && !strcmp(argv[1], "--verify-before-padding")) {
    verify_before_padding();
    return 0;
  }
  if (argc == 2 && !strcmp(argv[1], "--verify-before-overlap")) {
    verify_before_overlap();
    return 0;
  }
#endif
#ifdef CM5_NATIVE_LIMIT_TEST
  if (argc == 2 && (!strcmp(argv[1], "--verify-limits") ||
                    !strcmp(argv[1], "--verify-exact"))) {
    verify_limits(!strcmp(argv[1], "--verify-exact"));
    return 0;
  }
#endif
  if (argc == 3 && !strcmp(argv[1], "--verify-bound")) {
    TEST(!strcmp(argv[2], "normal"));
    bound_workers = 1;
    select_case(argv[2]);
    verify();
    return 0;
  }
  if (argc == 3 && !strcmp(argv[1], "--verify")) {
    silent_replay = !strcmp(argv[2], "silent");
    select_case(silent_replay ? "child" : argv[2]);
    verify();
    return 0;
  }
  const char *grant = NULL;
  char **worker_grants = NULL;
#ifdef CM5_AUTH
  if (argc == 5 + N && !strcmp(argv[3], "normal")) {
    grant = argv[4];
    worker_grants = argv + 5;
    bound_workers = 1;
  }
#ifdef CM5_NATIVE_RESTART_TEST
  if (argc == 5 + N && !strcmp(argv[3], "barrier")) {
    TEST(cut_map == 5 && cut_after == TILES);
    grant = argv[4];
    worker_grants = argv + 5;
  }
  if (argc == 5 + N && !strcmp(argv[3], "interrupt")) {
    grant = argv[4];
    worker_grants = argv + 5;
    interrupt_job = 1;
  }
  if ((argc == 7 + N || argc == 8 + N) && !strcmp(argv[3], "resume")) {
    grant = argv[4];
    worker_grants = argv + argc - N;
    resume_job = argv[5];
    restored = saved_mask(argv[6]);
    if (argc == 8 + N) {
      next_cut(argv[7]);
      interrupt_job = 1;
    }
  }
#endif
#endif
  TEST(argc == 4 || grant);
  keys = argv[1];
  if (grant && !strcmp(argv[3], "barrier"))
    wrong = 1;
  else
    select_case(argv[3]);
#ifdef CM5_NATIVE_RESTART_TEST
  if (worker_grants && getenv("CM5_TEST_CONFIRM"))
    confirm = 1;
#endif
  TEST(!atexit(cleanup));
  alarm(240);
  unsetenv("CM5_CHECKPOINT");
  unsetenv("CM5_CHECKPOINT_JOB");
  unsetenv("CM5_CRL_STATE");
  unsetenv("CM5_CRL_SYNC");
  unsetenv("CM5_FINISH_ACK");
  if (confirm)
    TEST(!setenv("CM5_FINISH_ACK", "1", 1));
  unsetenv("CM5_WORKER_PERMIT_DIR");
  if (worker_grants || finish_probe)
    TEST(!setenv("CM5_CRL_SYNC", "1", 1));
  unsetenv("CM5_PERMIT_DIR");
  unsetenv("CM5_WORKER_DIGESTS");
  unsetenv("CM5_CUT_BOARD");
  unsetenv("CM5_PAUSE_SIGNED");
  unsetenv("CM5_CUT_GATEWAY");
  unsetenv("CM5_KILL_AFTER_SAVE");
  unsetenv("CM5_TEST_HEADERS");
  unsetenv("CM5_TEST_PADDING");
  if (padding)
    TEST(!setenv("CM5_TEST_PADDING", "1", 1));
  long long started = monotonic_ms(), cut = 0;
  if (grant)
    coordinator(grant);
#ifdef CM5_NATIVE_RESTART_TEST
  // The coordinator already inherited its distribution list. Each
  // gateway also checks an independently provisioned operator list.
  const char *operator_list = getenv("CM5_TEST_OPERATOR_LIST");
  if (operator_list)
    TEST(grant && confirm && !setenv("CM5_CRL", operator_list, 1));
#endif
  char loader[4096], image[4096];
  for (int i = 0; i < N; i++) {
    const char *path = child_fault && i == 2 ? getenv("CM5_CHILD_BOARD") : argv[2];
#ifndef CM5_ETHERNET
    if (wrong && i != 2) path = getenv("CM5_NATIVE_BOARD");
#endif
    TEST(path && *path);
    TEST(snprintf(loader, sizeof(loader), "loader,file=%s/loader.elf,cpu-num=0",
                  path) < (int)sizeof(loader));
    TEST(snprintf(image, sizeof(image),
                  "loader,file=%s/agentos.img,addr=0x48000000",
                  path) < (int)sizeof(image));
    char ch[512], log[64];
    TEST(snprintf(sock[i], sizeof(sock[i]), "%s/%s%d", keys, argv[3], i) <
         (int)sizeof(sock[i]));
#ifdef CM5_ETHERNET
    char serial[64];
    char dump[128];
    snprintf(dump, sizeof(dump),
             "filter-dump,id=trace,netdev=w,file=link-%d.pcap", i);
#ifdef CM5_AUTH
    char uart[256];
    snprintf(
        uart, sizeof(uart),
        "socket,id=uart,path=%s.uart,server=on,wait=off,logfile=board-%d.log",
        sock[i], i);
    snprintf(serial, sizeof(serial), "chardev:uart");
#else
    snprintf(serial, sizeof(serial), "file:board-%d.log", i);
#endif
    snprintf(ch, sizeof(ch),
             "stream,id=w,server=on,addr.type=unix,addr.path=%s", sock[i]);
#else
    snprintf(ch, sizeof(ch),
             "socket,id=uart,path=%s,server=on,wait=on,logfile=board-%d.log",
             sock[i], i);
#endif
    snprintf(log, sizeof(log), "qemu-%d.log", i);
    char *q[] = {"qemu-system-aarch64",
                 "-accel",
                 "tcg",
                 "-machine",
                 "virt,virtualization=on,highmem=off,secure=off",
                 "-cpu",
                 "cortex-a57",
                 "-m",
                 "2G",
                 "-smp",
                 "1",
                 "-display",
                 "none",
                 "-monitor",
                 "none",
#ifdef CM5_ETHERNET
#ifdef CM5_AUTH
                 "-chardev",
                 uart,
#endif
                 "-serial",

                 serial,
                 "-netdev",
                 ch,
                 "-device",
                 "virtio-net-device,netdev=w,bus=virtio-mmio-bus.16,mac=02:00:"
                 "00:00:00:01,ctrl_vq=off,mq=off",
                 "-object",
                 dump,
#else
                 "-chardev",
                 ch,
                 "-serial",
                 "chardev:uart",
#endif
                 "-global",
                 "virtio-mmio.force-legacy=off",
                 "-chardev",
                 "null,id=cc",
                 "-device",
                 "virtio-serial-device,bus=virtio-mmio-bus.2,id=vser0",
                 "-device",
                 "virtserialport,bus=vser0.0,chardev=cc,name=cc.0,nr=1",
                 "-device",
                 loader,
                 "-device",
                 image,
                 NULL};
    board[i] = start(log, q, -1);
  }
#if defined(CM5_ETHERNET) && defined(CM5_AUTH)
  unsigned refused = 0;
#endif
  for (int i = 0; i < N; i++) {
    for (int j = 0; j < 1000 && access(sock[i], F_OK); j++)
      usleep(10000);
    TEST(!access(sock[i], F_OK));
#ifdef CM5_ETHERNET
    char serial[64];
    snprintf(serial, sizeof(serial), "board-%d.log", i);
#ifdef CM5_AUTH
    for (int j = 0; j < 3000 && !matches(serial, "CM5_BOOTSTRAP") &&
                    !matches(serial, "[child-spawn-parent] FAIL"); j++)
      usleep(10000);
    if (matches(serial, "CM5_BOOTSTRAP") != 1 ||
        matches(serial, "[child-spawn-parent] FAIL"))
      refused |= 1u << i;
#else
    for (int j = 0; j < 3000 && !matches(serial, AOS_LINK_READY); j++)
      usleep(10000);
    TEST(matches(serial, AOS_LINK_READY) == 1);
#endif
#endif
  }
#if defined(CM5_ETHERNET) && defined(CM5_AUTH)
  if (refused) {
    for (int i = 0; i < N; ++i) stop(board + i);
#ifdef CM5_CHECK_BUDGET
    TEST(startup_refusal && refused == (1u << 2));
    verify_startup_refusal();
    puts("{\"case\":\"startup\",\"boards\":6,\"keys_issued\":0,\"tiles\":0,\"passed\":true}");
    return 0;
#else
    TEST(!refused);
#endif
  }
#ifdef CM5_CHECK_BUDGET
  TEST(!startup_refusal);
  for (int i = 0; i < N; ++i) {
    char serial[64];
    snprintf(serial, sizeof(serial), "board-%d.log", i);
    verify_tile_budget(serial, 0, 0, 0, 1);
  }
#endif
  /* Finish every startup probe before generating even the first board key. */
#if defined(CM5_UART_FAULT) && CM5_UART_FAULT != 3
  char a[108], b[108];
  TEST(snprintf(a, sizeof(a), "%s.uart", sock[2]) < (int)sizeof(a));
  TEST(snprintf(b, sizeof(b), "%s.uart", sock[3]) < (int)sizeof(b));
#if CM5_UART_FAULT == 1
  TEST(!renameat2(AT_FDCWD, a, AT_FDCWD, b, RENAME_EXCHANGE));
#elif CM5_UART_FAULT == 2
  TEST(!unlink(a));
#elif CM5_UART_FAULT != 4
#error "unknown UART fault"
#endif
#endif
  int uart_fd[N];
  for (int i = 0; i < N; ++i)
    uart_fd[i] = board_uart(i, board[i]);
#if CM5_UART_FAULT == 4
  TEST(!renameat2(AT_FDCWD, a, AT_FDCWD, b, RENAME_EXCHANGE));
#endif
  for (int i = 0; i < N; ++i) {
#if CM5_UART_FAULT == 3
    if (i == 2) stop(board + i);
#endif
    char serial[64];
    snprintf(serial, sizeof(serial), "board-%d.log", i);
    provision(i, uart_fd[i], serial, prefix_for(i), worker_grants != NULL);
  }
#endif
  if (!grant)
    coordinator(NULL);
  for (int i = 0; i < N; i++) {
    char slot[12], cert[256], log[64];
    snprintf(slot, sizeof(slot), "%d", i);
    snprintf(cert, sizeof(cert), "%s/worker-%d", keys, i);
    snprintf(log, sizeof(log), "worker-%d.log", i);
    char *args[] = {"../gateway", "worker", "127.0.0.1", port, cert,
                    "software",   "-",      slot,        NULL};
    if (pinned_gateway)
      args[0] = "../gateway-pinned";
    if (worker_grants) {
      char state[512];
      TEST(snprintf(state, sizeof(state), "%s/policy-worker-%d", keys, i) <
           (int)sizeof(state));
      TEST(!setenv("CM5_CRL_STATE", state, 1) &&
           !setenv("CM5_WORKER_PERMIT_DIR", worker_grants[i], 1));
    }
    worker[i] = start(log, args, i);
    unsetenv("CM5_CRL_STATE");
    unsetenv("CM5_WORKER_PERMIT_DIR");
#ifdef CM5_AUTH
    OPENSSL_cleanse(&launch_keys[i], sizeof(launch_keys[i]));
#endif
  }
  if (child_fault) {
    expect(worker + 2, 2);
    for (int j = 0; j < 500 && !matches("board-2.log", "[child-spawn-parent] FAIL"); j++)
      usleep(10000);
    TEST(matches("board-2.log", response_fault ? response_fault
                                : stalled ? "[child-spawn-parent] FAIL tile timeout"
                                        : "[child-spawn-parent] FAIL tile payload") == 1);
  } else if (wrong) {
    expect(worker + 2, 2);
    TEST(matches("worker-2.log", "rejected result 2 5 192 96") == 1);
  } else if (loss) {
    int status;
    TEST(waitpid(worker[2], &status, WUNTRACED) == worker[2]);
    if (!WIFSTOPPED(status)) {
      worker[2] = 0;
      TEST(0);
    }
    TEST(WSTOPSIG(status) == SIGSTOP &&
         matches("worker-2.log", pause_dispatch() ? "paused signed tile 2 5 192"
                                 : unacked ? "uncredited 2 5 192 96 0"
                                         : "cut before send 2 5 192") == 1);
    cut = monotonic_ms();
    if (pause_dispatch()) {
      if (dispatch_withdraw)
        TEST(!rename("withdraw.der", "local.der"));
      else
        TEST(!sleep(31)); // exceed the unmodified 30 s tile deadline
      TEST(!kill(worker[2], SIGCONT));
      expect(worker + 2, 2);
    } else if (unacked) {
      TEST(!kill(worker[2], SIGKILL));
      TEST(waitpid(worker[2], &status, 0) == worker[2]);
      worker[2] = 0;
      TEST(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
      fprintf(stderr,
              "gateway 2 reaped after signed reply on map 5 offset 192\n");
    } else {
      TEST(!kill(board[2], SIGKILL));
      TEST(waitpid(board[2], &status, 0) == board[2]);
      board[2] = 0;
      TEST(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
      fprintf(stderr, "board 2 reaped after SIGKILL on map 5 offset 192\n");
      TEST(!kill(worker[2], SIGCONT));
      expect(worker + 2, 2);
    }
  }
#ifdef CM5_NATIVE_RESTART_TEST
  if (wrong && grant) {
    expect(&root, 2);
    for (int i = 0; i < N; ++i) {
      if (i != 2)
        expect(worker + i, 2);
      int status;
      TEST(!kill(board[i], SIGKILL));
      TEST(waitpid(board[i], &status, 0) == board[i]);
      board[i] = 0;
      TEST(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
    }
    saved_prefix((1u << TILES) - 1);
    puts("{\"policy_denied\":6,\"boards_reaped\":6,\"workers_reaped\":6}");
    return 0;
  }
  if (interrupt_job) {
    int status;
    if (gap_case()) {
      TEST(waitpid(worker[2], &status, WUNTRACED) == worker[2]);
      if (!WIFSTOPPED(status)) {
        worker[2] = 0;
        TEST(0);
      }
      TEST(WSTOPSIG(status) == SIGSTOP);
    }
    TEST(waitpid(root, &status, 0) == root);
    root = 0;
    TEST(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
    for (int i = 0; i < N; i++) {
      TEST(!kill(worker[i], SIGKILL));
      TEST(waitpid(worker[i], &status, 0) == worker[i]);
      worker[i] = 0;
      if (gap_case() && i == 2)
        TEST(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
      TEST(!kill(board[i], SIGKILL));
      TEST(waitpid(board[i], &status, 0) == board[i]);
      board[i] = 0;
      TEST(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
    }
    TEST(matches("root.log", "joined ") == N &&
         matches("root.log", "\"step\":") == cut_map - 1);
    puts("{\"coordinator_killed\":true,\"boards_reaped\":6,\"workers_reaped\":"
         "6}");
    return 0;
  }
#endif
#ifdef CM5_NATIVE_LIMIT_TEST
  expect(&root, 2);
  for (int i = 0; i < N; ++i)
    expect(worker + i, 2);
  verify_limits(1);
  return 0;
#endif
  if (retire_withdraw) {
    int status;
    TEST(confirm && prefix_for(0) == AOS_LINK_MAPS);
    TEST(waitpid(worker[0], &status, WUNTRACED) == worker[0] &&
         WIFSTOPPED(status) && WSTOPSIG(status) == SIGSTOP);
    TEST(matches("worker-0.log", retire_marker()) == 1 &&
         matches("worker-0.log", "parked finish denied") == 1 &&
         matches("root.log", "\"verified\":true") == AOS_LINK_MAPS &&
         !matches("root.log", "finish_confirmed") &&
         waitpid(root, &status, WNOHANG) == 0);
    TEST(!rename("withdraw.der", "local.der"));
    TEST(!kill(worker[0], SIGCONT));
  }
  if (!confirm || !finish_probe)
    expect(&root, confirm && unconfirmed_slots() ? 3 : 0);
  long long end = monotonic_ms();
  if (finish_probe) {
    int status;
    TEST(waitpid(worker[0], &status, WUNTRACED) == worker[0] &&
         WIFSTOPPED(status) && WSTOPSIG(status) == SIGSTOP);
    TEST(matches("worker-0.log", pause_marker()) == 1);
    if (confirm)
      TEST(matches("root.log", "\"verified\":true") == AOS_LINK_MAPS &&
           !matches("root.log", "finish_confirmed") &&
           waitpid(root, &status, WNOHANG) == 0);
    if (withdraw)
      TEST(!rename("withdraw.der", "local.der"));
    TEST(!kill(worker[0], SIGCONT));
    if (confirm) {
      expect(&root, withdraw ? 3 : 0);
      end = monotonic_ms();
    }
  }
  for (int i = 0; i < N; i++)
    if (worker[i])
      expect(worker + i, requests || ((withdraw || retire_withdraw) && !i) ? 2 : 0);
#ifdef CM5_NET_PROBE
  for (int i = 0; i < N; i++) {
    char serial[64];
    snprintf(serial, sizeof(serial), "board-%d.log", i);
    for (int j = 0; j < 500 && !matches(serial, PARENT_FAULT); j++)
      usleep(10000);
  }
#endif
  verify();
  printf("{\"case\":\"%s\",\"boards\":6,\"tiles\":144,\"native_executions\":%u,"
         "\"retries\":%d,"
#ifdef CM5_NET_PROBE
         "\"parent_probe\":%d,\"verified_faults\":6,"
#endif
         "\"start_to_coordinator_exit_ms\":%lld,\"cut_to_coordinator_exit_ms\":"
         "%lld,"
         "\"passed\":true}\n",
         argv[3], AOS_LINK_MAPS * TILES + unacked + wrong + child_fault -
                      (restored ? (cut_map - 1) * TILES + cut_after : 0), loss,
#ifdef CM5_NET_PROBE
         CM5_NET_PROBE,
#endif
         end - started, cut ? end - cut : 0);
}
