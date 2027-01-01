// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static pid_t pids[20];
static unsigned children;
static const char *bin, *shader, *keys, *scenario;
static char port[12];
static char checkpoint[4096];
static char worker_state[4096];
static const char *expected_job, *checkpoint_scope;
static const char *policy_state;
#define ASSERT(x)                                                              \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "test failed at %d: %s\n", __LINE__, #x);                \
      exit(1);                                                                 \
    }                                                                          \
  } while (0)

static void cleanup(void) {
  for (unsigned i = 0; i < children; i++)
    if (pids[i] > 0) {
      kill(pids[i], SIGKILL);
      waitpid(pids[i], NULL, 0);
    }
}
static int request_test(void) {
  return !strcmp(scenario, "requests") || !strcmp(scenario, "bad-header") ||
         !strcmp(scenario, "request-clock") ||
         !strcmp(scenario, "request-tail") || !strcmp(scenario, "welcome-tail");
}
static int acceptance_test(void) {
  return !strcmp(scenario, "acceptance-expiry") ||
         !strcmp(scenario, "issuer-expiry") ||
         !strcmp(scenario, "crl-accept") || !strcmp(scenario, "crl-refresh") ||
         !strcmp(scenario, "crl-policy-write") ||
         !strcmp(scenario, "crl-rollback") ||
         !strcmp(scenario, "crl-conflict") || !strcmp(scenario, "crl-missing");
}
static unsigned launch(const char *label, const char *id, const char *slot,
                       const char *fault, const char *program) {
  ASSERT(children < 20);
  char path[4096], log[100];
  ASSERT(snprintf(path, sizeof(path), "%s/%s", keys, id) < (int)sizeof(path));
  snprintf(log, sizeof(log), "%s-%s.log", scenario, label);
  pid_t parent = getpid();
  pid_t pid = fork();
  ASSERT(pid >= 0);
  if (!pid) {
    if (prctl(PR_SET_PDEATHSIG, SIGKILL) || getppid() != parent)
      _exit(98);
    if (!freopen(log, "w", stdout) || dup2(1, 2) < 0)
      _exit(99);
    unsetenv("CM5_SUPERVISOR_FAULT");
    unsetenv("CM5_CRL");
    unsetenv("CM5_CRL_SYNC");
    unsetenv("CM5_FINISH_ACK");
    if (!strncmp(scenario, "crl-sync-confirm-", 17) &&
        !(slot && !strcmp(scenario, "crl-sync-confirm-mixed")))
      ASSERT(!setenv("CM5_FINISH_ACK", "1", 1));
    if ((!strncmp(scenario, "crl-sync-confirm-", 17) &&
         strcmp(scenario, "crl-sync-confirm-damage") &&
         strcmp(scenario, "crl-sync-confirm-stall")) ||
        !strcmp(scenario, "crl-sync-downgrade"))
      bin = "./pool-net";
    unsetenv("CM5_CRL_STATE");
    unsetenv("CM5_STOP_STAGED");
    unsetenv("CM5_STOP_PUBLISHED");
    unsetenv("CM5_SHORT_POLICY");
    unsetenv("CM5_BAD_LIST");
    unsetenv("CM5_BAD_ACK");
    unsetenv("CM5_TEST_DELIVERY");
    unsetenv("CM5_LIST_TAIL");
    if (!slot && !strcmp(scenario, "crl-sync-tail"))
      ASSERT(!setenv("CM5_LIST_TAIL", "1", 1));
    if (!strncmp(scenario, "crl-sync-", 9)) {
      // Use the normal coordinator and workers together for the
      // six-directory restart sequence. Only the crash tests need hooks.
      if (!strncmp(scenario, "crl-sync-fleet-", 15)) {
        bin = "./pool-net";
        if (slot) {
          char state[4096];
          ASSERT(snprintf(state, sizeof(state), "%s/fleet-%s", keys, slot) <
                 (int)sizeof(state));
          ASSERT(!setenv("CM5_CRL_STATE", state, 1));
        }
      }
      if (slot && !strcmp(slot, "0") && !strncmp(scenario, "crl-sync-state-", 15)) {
        ASSERT(!setenv("CM5_CRL_STATE", worker_state, 1));
        if (!strcmp(scenario, "crl-sync-state-short"))
          ASSERT(!setenv("CM5_SHORT_POLICY", "1", 1));
        if (!strcmp(scenario, "crl-sync-state-stage"))
          ASSERT(!setenv("CM5_STOP_STAGED", "1", 1));
        if (!strcmp(scenario, "crl-sync-state-commit"))
          ASSERT(!setenv("CM5_STOP_PUBLISHED", "1", 1));
      }
      if (!slot || strcmp(scenario, "crl-sync-mixed"))
        ASSERT(!setenv("CM5_CRL_SYNC", "1", 1));
      if (!strcmp(scenario, "crl-sync-corrupt"))
        ASSERT(!setenv("CM5_BAD_LIST", "1", 1));
      if (!strncmp(scenario, "crl-sync-ack-", 13))
        ASSERT(!setenv("CM5_BAD_ACK", scenario + 13, 1));
      if (!slot && (!strncmp(scenario, "crl-sync-send-", 14) ||
                    !strcmp(scenario, "crl-sync-state-withdraw"))) {
        char from[4096];
        const char *list = !strcmp(scenario, "crl-sync-state-withdraw")
                               ? "revoked" : scenario + 14;
        ASSERT(snprintf(from, sizeof(from), "%s/%s.der", keys, list) <
               (int)sizeof(from));
        ASSERT(!setenv("CM5_TEST_DELIVERY", from, 1));
      }
    }
    if (!strncmp(scenario, "crl-", 4) && strcmp(scenario, "crl-downgrade") &&
        !(slot && !strcmp(scenario, "crl-mixed"))) {
      char list[4096];
      int rotate_worker = !strcmp(scenario, "crl-worker") ||
                          !strncmp(scenario, "crl-sync-finish-", 16);
      const char *source = slot || rotate_worker
                               ? "current.der" : "live.der";
      if (slot && !strcmp(slot, "0") && rotate_worker)
        source = "live.der";
      if (slot && !strcmp(scenario, "crl-sync-state-local"))
        source = "revoked.der";
      ASSERT(snprintf(list, sizeof(list), "%s/%s", keys, source) <
             (int)sizeof(list));
      ASSERT(!setenv("CM5_CRL", list, 1));
    }
    unsetenv("CM5_PAUSE_ACCEPTANCE");
    unsetenv("CM5_STOP_SEND");
    unsetenv("CM5_STOP_LAST");
    unsetenv("CM5_STOP_MAP");
    unsetenv("CM5_WATCH_REJOIN");
    if (!slot && !strcmp(scenario, "stale-rejoin"))
      ASSERT(!setenv("CM5_WATCH_REJOIN", "1", 1));
    unsetenv("CM5_STOP_DISTRIBUTION");
    unsetenv("CM5_STOP_BETWEEN_FINISH");
    if (!slot && !strncmp(scenario, "crl-between-", 12))
      ASSERT(!setenv("CM5_STOP_BETWEEN_FINISH", "1", 1));
    if (!slot && !strcmp(scenario, "publication-expiry"))
      ASSERT(!setenv("CM5_STOP_MAP", "1", 1));
    if (!slot && !strncmp(scenario, "crl-publish-", 12))
      ASSERT(!setenv("CM5_STOP_MAP",
                     !strcmp(scenario, "crl-publish-cpu") ? "1" : "2", 1));
    if (!slot && !strcmp(scenario, "deadline-send"))
      ASSERT(!setenv("CM5_STOP_SEND", "1", 1));
    if (!slot && (!strcmp(scenario, "deadline-accept") ||
                  !strcmp(scenario, "job-seed")))
      ASSERT(!setenv("CM5_STOP_LAST", "1", 1));
    if (!slot && acceptance_test())
      ASSERT(!setenv("CM5_PAUSE_ACCEPTANCE", "1", 1));
    unsetenv("CM5_INVALID_REQUESTS");
    if (!slot && (request_test() || !strcmp(scenario, "execution-clock")))
      ASSERT(!setenv("CM5_INVALID_REQUESTS", scenario, 1));
    unsetenv("CM5_CHECKPOINT");
    unsetenv("CM5_CHECKPOINT_JOB");
    unsetenv("CM5_CHECKPOINT_SCOPE");
    if (!slot && checkpoint_scope)
      ASSERT(!setenv("CM5_CHECKPOINT_SCOPE", checkpoint_scope, 1));
    unsetenv("CM5_PERMIT_DIR");
    if (!slot && policy_state)
      ASSERT(!setenv("CM5_CRL_STATE", policy_state, 1));
    if (!slot && expected_job)
      ASSERT(!setenv("CM5_CHECKPOINT_JOB", expected_job, 1));
    unsetenv("CM5_PAUSE_RESTORE");
    if (!slot && (!strcmp(scenario, "crl-restore") ||
                  !strcmp(scenario, "crl-local-live") ||
                  !strcmp(scenario, "restore-expiry")))
      ASSERT(!setenv("CM5_PAUSE_RESTORE", "1", 1));
    unsetenv("CM5_BUFFER_SHIFT");
    if (!slot && !strncmp(scenario, "job-", 4))
      ASSERT(!setenv("CM5_BUFFER_SHIFT", "-24", 1));
    if (!slot && !strcmp(scenario, "restore-expiry"))
      ASSERT(!setenv("CM5_BUFFER_SHIFT", "-24", 1));
    if (!slot && !strncmp(scenario, "shift", 5))
      ASSERT(!setenv("CM5_BUFFER_SHIFT", scenario + 5, 1));
    unsetenv("CM5_WORKER_DIGESTS");
    if (!slot && (request_test() || !strcmp(scenario, "repinned") ||
                  !strcmp(scenario, "malformed"))) {
      char manifest[4096];
      const char *base = request_test()                  ? "ordinary"
                         : !strcmp(scenario, "repinned") ? scenario
                                                         : label;
      ASSERT(snprintf(manifest, sizeof(manifest), "%s/%s", keys, base) <
             (int)sizeof(manifest));
      ASSERT(!setenv("CM5_WORKER_DIGESTS", manifest, 1));
    }
    if (slot && request_test())
      bin = "./pool-net";
    if (slot && !strcmp(scenario, "repinned") &&
        (!strcmp(slot, "1") || !strcmp(label, "misplaced")))
      bin = "./pool-net";
    unsetenv("CM5_CRASH_COORDINATOR");
    unsetenv("CM5_CHANGED_INPUT");
    unsetenv("CM5_BAD_CHECKPOINT");
    if (!slot && !strcmp(scenario, "wrong-compute"))
      ASSERT(!setenv("CM5_BAD_CHECKPOINT", "1", 1));
    if (!slot && checkpoint[0]) {
      if (!strcmp(scenario, "storage")) {
        struct rlimit size = {4096, 4096};
        ASSERT(signal(SIGXFSZ, SIG_DFL) != SIG_ERR &&
               !setrlimit(RLIMIT_FSIZE, &size));
      }
      ASSERT(!setenv("CM5_CHECKPOINT", checkpoint, 1));
      if (!strcmp(scenario, "crash"))
        ASSERT(!setenv("CM5_CRASH_COORDINATOR", "1", 1));
      if (!strcmp(scenario, "changed"))
        ASSERT(!setenv("CM5_CHANGED_INPUT", "1", 1));
    }
    if (!slot &&
        (!strcmp(scenario, "blocked-send") || !strcmp(scenario, "resume-send")))
      setenv("CM5_SMALL_SEND", "1", 1);
    else
      unsetenv("CM5_SMALL_SEND");
    if (fault)
      setenv("CM5_SUPERVISOR_FAULT", fault, 1);
    if (!strcmp(label, "no-icd") || !strcmp(program, "-"))
      ASSERT(!setenv("VK_DRIVER_FILES", "/dev/null", 1));
    if (!strcmp(label, "one-thread"))
      ASSERT(!setenv("OMP_THREAD_LIMIT", "1", 1));
    int hardware = !strcmp(label, "gpu") || !strcmp(scenario, "same-boot") ||
                   !strcmp(scenario, "exclusive");
    if (!strcmp(scenario, "malformed") || !strcmp(scenario, "shader-input") ||
        !strcmp(scenario, "credential-input"))
      alarm(5);
    execl(bin, bin, slot ? "worker" : "coordinator", "127.0.0.1",
          slot ? port : "0", path, hardware ? "v3dv" : "software", program,
          slot, (char *)NULL);
    _exit(97);
  }
  pids[children] = pid;
  return children++;
}

static void expect(unsigned i, int code) {
  int status;
  ASSERT(pids[i] > 0 && waitpid(pids[i], &status, 0) == pids[i]);
  pids[i] = 0;
  if (code != 137 && WIFSIGNALED(status))
    fprintf(stderr, "%s child %u signal %d\n", scenario, i, WTERMSIG(status));
  if (code == 137)
    ASSERT(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL);
  else
    ASSERT(WIFEXITED(status) && WEXITSTATUS(status) == code);
}

static unsigned occurrences(const char *label, const char *needle) {
  char path[100], line[2048];
  snprintf(path, sizeof(path), "%s-%s.log", scenario, label);
  FILE *f = fopen(path, "r");
  if (!f)
    return 0;
  unsigned n = 0;
  while (fgets(line, sizeof(line), f))
    n += strstr(line, needle) != NULL;
  fclose(f);
  return n;
}
static unsigned matches(const char *needle) {
  return occurrences("root", needle);
}
static void wait_label(const char *label, const char *needle) {
  for (int i = 0; i < 500; i++) {
    if (occurrences(label, needle))
      return;
    usleep(10000);
  }
  ASSERT(occurrences(label, needle));
}
static void wait_for(const char *needle) {
  wait_label("root", needle);
}
static void verify_distribution(const char *file, int failed, int rejoin,
                                unsigned maps) {
  FILE *f = fopen(file, "r");
  ASSERT(f);
  char line[2048];
  unsigned seen = 0;
  while (fgets(line, sizeof(line), f)) {
    if (strncmp(line, "{\"map\":", 7))
      continue;
    unsigned map, tiles, retries, c[6];
    ASSERT(sscanf(line,
                  "{\"map\":%u,\"tiles\":%u,\"retries\":%u,\"completed\":[%u,%"
                  "u,%u,%u,%u,%u]}",
                  &map, &tiles, &retries, c, c + 1, c + 2, c + 3, c + 4,
                  c + 5) == 9);
    ASSERT(map == seen + 1 && tiles == (maps == 9 && map <= 3 ? 6u : 24u));
    ASSERT(retries == (unsigned)(failed && map == 5));
    unsigned total = 0;
    int resume = !strcmp(scenario, "resume");
    unsigned reused = resume ? (map < 5 ? tiles : map == 5 ? 3 : 0) : 0;
    for (unsigned i = 0; i < 6; ++i) {
      int absent = failed && i == 1 && (map == 5 || (map > 5 && !rejoin));
      if (reused == tiles)
        absent = 1;
      ASSERT(c[i] <= tiles && (c[i] == 0) == absent);
      total += c[i];
    }
    ASSERT(total + reused == tiles);
    ++seen;
  }
  fclose(f);
  ASSERT(seen == maps);
}

static int silent_client(void) {
  int fd = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, 0);
  struct sockaddr_in addr = {.sin_family = AF_INET,
                             .sin_port = htons(atoi(port)),
                             .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
  ASSERT(fd >= 0 && !connect(fd, (struct sockaddr *)&addr, sizeof(addr)));
  return fd;
}
static void expect_eof(int fd, int ms) {
  struct pollfd p = {fd, POLLIN, 0};
  char byte;
  ASSERT(poll(&p, 1, ms) == 1 && read(fd, &byte, 1) == 0);
  close(fd);
}

static void flip_word(const char *name);
#include "test_job_claim.h"
static void read_job_id(char id[65]);
#include "test_revocation.h"

static void run(const char *name, int rejoin, int stale) {
  scenario = name;
  int wrong = !strcmp(name, "wrong-server");
  int backpressure = !strcmp(name, "blocked-send");
  int resume_send = !strcmp(name, "resume-send");
  unsigned bad_map = !strcmp(name, "wrong-cpu")         ? 1
                     : !strcmp(name, "wrong-generated") ? 3
                     : !strcmp(name, "wrong-compute")   ? 5
                                                        : 0;
  int paused = backpressure || !strcmp(name, "pause");
  int failed = paused || rejoin || !strcmp(name, "degraded");
  char file[100];
  snprintf(file, sizeof(file), "%s-root.log", name);
  ASSERT(!unlink(file) || errno == ENOENT);
  int members = !strcmp(name, "members");
  int changed_server = !strcmp(name, "new-server");
  int changed_worker = !strcmp(name, "new-worker");
  const char *server_id = wrong ? "worker-0"
                          : changed_server || !strcmp(name, "many-server")
                              ? name
                              : "coordinator";
  unsigned server = launch("root", server_id, NULL, NULL, shader);
  if (!strncmp(name, "roster-", 7)) {
    expect(server, 2);
    ASSERT(matches("checkpoint rejected") == 1 && !matches("\"port\":"));
    goto passed;
  }
  if (changed_server || !strcmp(name, "damaged-roster") ||
      !strcmp(name, "missing-roster")) {
    expect(server, 2);
    const char *reason = changed_server                    ? "saved.coordinator"
                         : !strcmp(name, "damaged-roster") ? "actual, stored"
                                                           : "e->d_name";
    ASSERT(matches("checkpoint rejected") == 1 && matches(reason) == 1 &&
           !matches("\"port\":"));
    goto passed;
  }
  wait_for("\"port\":");
  if (!strcmp(name, "crash")) {
    expect(launch("second", "coordinator", NULL, NULL, shader), 2);
    ASSERT(occurrences("second", "flock") == 1);
  }
  FILE *f = fopen(file, "r");
  ASSERT(f && fscanf(f, "{\"port\":%5[0-9]", port) == 1);
  fclose(f);
  unsigned workers[6];
  if (strstr(name, "expiry")) {
    int during_policy = !strcmp(name, "crl-expiry");
    int stopped = !strcmp(name, "paused-expiry") || during_policy;
    int acceptance = acceptance_test();
    int restore = !strcmp(name, "restore-expiry");
    int publish = !strcmp(name, "publication-expiry");
    int pause = stopped || acceptance || restore || publish;
    ASSERT(getenv("CM5_TEST_END"));
    time_t end = atol(getenv("CM5_TEST_END"));
    workers[0] = launch("0", "worker-0", "0", name, shader);
    wait_for("joined 0 after map 0");
    for (int i = 1; i <= 6; ++i) {
      if (i == (pause ? 6 : 1)) {
        pid_t pid = pids[stopped ? workers[0] : server];
        if (pause) {
          int status;
          ASSERT(waitpid(pid, &status, WUNTRACED) == pid && WIFSTOPPED(status));
        }
        ASSERT(time(NULL) < end);
        while (time(NULL) <= end)
          usleep(10000);
        if (pause)
          ASSERT(!kill(pid, SIGCONT));
      }
      if (i < 6) {
        char id[] = "worker-0";
        id[7] += i;
        workers[i] = launch(id + 7, id, id + 7, NULL, shader);
      }
    }
    expect(server, stopped ? 0 : 2);
    ASSERT(matches("joined ") == 6);
    if (stopped) {
      expect(workers[0], 2);
      if (during_policy) {
        ASSERT(occurrences("0", "paused after local CRL check 17") == 1 &&
               !occurrences("0", "executed expired tile"));
        ASSERT(matches("\"map\":1,\"tiles\":6,\"retries\":1,\"completed\":[0,") == 1);
      }
      ASSERT(occurrences("0", "credential expired before execution") == 1 &&
             matches("\"retries\":1,") == 1 && matches("\"verified\":true") == 9);
      for (int i = 1; i < 6; ++i)
        expect(workers[i], 0);
    } else if (publish) {
      ASSERT(matches("paused before map publication 1 tiles 6") == 1 &&
             matches("credential expired before publication") == 1 &&
             matches("pending map output untouched") == 1 &&
             !matches("\"map\":") && !matches("\"verified\":"));
      cleanup();
    } else if (restore) {
      ASSERT(matches("paused during restored tile verification") == 1 &&
             matches("credential expired before restore") == 1 &&
             matches("restore output untouched") == 1 &&
             !matches("\"resume\":") && !matches("\"map\":"));
      cleanup();
    } else {
      ASSERT(matches(acceptance ? "credential expired before acceptance"
                                : "credential expired before dispatch") == 1 &&
             !matches("\"map\":"));
      cleanup();
    }
    goto passed;
  }
  if (!strcmp(name, "empty-probe")) {
    expect(launch("early", "worker-0", "0", name, shader), 2);
    ASSERT(occurrences("early", "incomplete probe exited zero") == 1 &&
           occurrences("early", "worker_ready") == 1 && !matches("joined "));
    cleanup();
    goto passed;
  }
  if (!strcmp(name, "probe-tail")) {
    expect(launch("tail", "worker-0", "0", "probe-tail", shader), 2);
    ASSERT(occurrences("tail", "compute rejected !memcmp") == 1 &&
           occurrences("tail", "worker_ready") == 1 && !matches("joined "));
    cleanup();
    goto passed;
  }
  if (!strcmp(name, "shader-admission") || !strcmp(name, "bad-four") ||
      !strcmp(name, "bad-five")) {
    expect(launch("mismatch", "worker-0", "0", NULL, shader), 2);
    const char *reason = !strcmp(name, "bad-five")
                             ? "compute rejected shader probe width 5"
                             : "compute rejected shader probe width 4";
    ASSERT(occurrences("mismatch", reason) == 1 &&
           occurrences("mismatch", "worker_ready") == 1 &&
           !matches("joined ") && !matches("\"map\":"));
    cleanup();
    goto passed;
  }
  int late = !strcmp(name, "late");
  int watchdog = late || !strcmp(name, "timeouts");
  if (watchdog) {
    unsigned probe = launch("probe", "worker-1", "1",
                            late ? "late-probe" : "stop-probe", shader);
    siginfo_t info = {0};
    for (unsigned j = 0; j < 2000; j++) {
      ASSERT(!waitid(P_PID, pids[probe], &info, WEXITED | WNOHANG | WNOWAIT));
      if (info.si_pid)
        break;
      usleep(10000);
    }
    ASSERT(occurrences("probe", late ? "discarded late probe"
                                     : "probe stopped after pipeline") == 1);
    ASSERT(info.si_pid == pids[probe]);
    expect(probe, 2);
    ASSERT(occurrences("probe", "reaped expired probe") == 1 &&
           occurrences("probe", "worker_ready") == 1 && !matches("joined "));
  }
  int stalled = !strcmp(name, "stalled-join");
  int silent[2] = {-1, -1};
  unsigned partial = 0;
  if (stalled) {
    silent[0] = silent_client();
    silent[1] = silent_client();
  }
  if (!strcmp(name, "join-limit")) {
    int pending[12];
    for (int wave = 0; wave < 2; ++wave) {
      for (unsigned i = 0; i < 12; ++i)
        pending[i] = silent_client();
      expect_eof(silent_client(), 1000);
      for (unsigned i = 0; i < 12; ++i)
        expect_eof(pending[i], 4000);
    }
    ASSERT(matches("reject timeout") == 12 && !matches("joined "));
  }
  if (!strcmp(name, "repinned")) {
    // Slot one accepts the ordinary executable. Present it first as slot
    // zero using valid credentials for zero. No global allowlist fallback.
    expect(launch("misplaced", "worker-0", "0", NULL, shader), 2);
    ASSERT(matches("reject binary") == 1 && !matches("joined"));
  }
  if (members) {
    // The first worker runs the 15 s compute probe before TLS. The coordinator
    // records its refusal before closing the connection. Check both ends.
    expect(launch("multi", "many-worker", "0", NULL, shader), 2);
    ASSERT(matches("reject identity") == 1 && !matches("joined "));
  }
  int unsolicited = !strcmp(name, "unsolicited");
  if (unsolicited) {
    unsigned extra = launch("extra", "alternate", "0", "extra-hello", shader);
    wait_for("reject extra-hello");
    expect(extra, 2);
    ASSERT(!matches("joined "));
    unsigned idle = launch("idle", "worker-0", "0", "idle-input", shader);
    wait_for("unexpected input 0 after map 0");
    expect(idle, 2);
    expect(launch("alternate", "alternate", "0", NULL, shader), 2);
    ASSERT(matches("reject credential") == 1 && matches("joined ") == 1 &&
           !matches("\"map\":"));
  }
  if (changed_worker) {
    expect(launch("alternate", "alternate", "0", NULL, shader), 2);
    ASSERT(matches("reject credential") == 1 && !matches("joined ") &&
           !matches("\"resume\":"));
    cleanup();
    goto passed;
  }
  int overlong = !strcmp(name, "long-result") || !strcmp(name, "long-retry");
  workers[0] = launch("0", "worker-0", "0", overlong ? name : NULL, shader);
  if (wrong || !strcmp(name, "many-server")) {
    expect(workers[0], 2);
    ASSERT(occurrences("0", "handshake(s, until)") == 1);
    wait_for("reject authentication");
    ASSERT(!matches("joined"));
    cleanup();
    goto passed;
  }
  wait_for("joined 0 after map 0");
  if (!strcmp(name, "welcome-tail")) {
    expect(workers[0], 2);
    ASSERT(occurrences("0", "rejected welcome trailing data") == 1);
    cleanup();
    goto passed;
  }
  if (!strcmp(name, "exclusive")) {
    ASSERT(!unlink("exclusive-other.log") || errno == ENOENT);
    ASSERT(!unlink("exclusive-busy.log") || errno == ENOENT);
    launch("other", "coordinator", NULL, NULL, shader);
    wait_label("other", "\"port\":");
    f = fopen("exclusive-other.log", "r");
    ASSERT(f && fscanf(f, "{\"port\":%5[0-9]", port) == 1);
    fclose(f);
    ASSERT(!kill(pids[workers[0]], SIGSTOP));
    int status;
    ASSERT(waitpid(pids[workers[0]], &status, WUNTRACED) == pids[workers[0]] &&
           WIFSTOPPED(status));
    // The production executable must ignore the fixture's alternate bind.
    unsigned rival = launch("busy", "worker-1", "1", "peer-domain", shader);
    for (int i = 0; i < 500 && !occurrences("busy", "hardware claim") &&
                        !occurrences("other", "joined "); i++)
      usleep(10000);
    ASSERT(!occurrences("other", "joined ") &&
           occurrences("busy", "hardware claim") == 1);
    expect(rival, 2);
    ASSERT(!kill(pids[workers[0]], SIGKILL));
    expect(workers[0], 137);
    wait_for("disconnected 0");
    launch("replacement", "worker-1", "1", NULL, shader);
    wait_label("other", "joined 1 after map 0");
    ASSERT(occurrences("other", "joined ") == 1 && matches("joined ") == 1);
    cleanup();
    goto passed;
  }
  if (members) {
    expect(launch("alias", "alias", "1", NULL, shader), 2);
    ASSERT(matches("reject shared-key") == 1);
    expect(launch("server-key", "server-key", "1", NULL, shader), 2);
    ASSERT(occurrences("server-key", "handshake(s, until)") == 1);
    ASSERT(!kill(pids[workers[0]], SIGKILL));
    expect(workers[0], 137);
    wait_for("disconnected 0 after map 0");
    expect(launch("offline", "alias", "1", NULL, shader), 2);
    ASSERT(matches("reject shared-key") == 2);
    expect(launch("renewed", "renewed", "0", NULL, shader), 2);
    expect(launch("alternate", "alternate", "0", NULL, shader), 2);
    ASSERT(matches("reject credential") == 2 && matches("joined ") == 1 &&
           !matches("\"map\":"));
    workers[0] = launch("replacement", "worker-0", "0", NULL, shader);
  }
  int vacant = !strcmp(name, "vacant");
  if (vacant || !strcmp(name, "early-loss")) {
    ASSERT(!kill(pids[workers[0]], SIGKILL));
    expect(workers[0], 137);
    if (!vacant) {
      wait_for("disconnected 0 after map 0");
      expect(launch("impostor", "worker-1", "0", NULL, shader), 2);
      ASSERT(matches("reject identity") == 1 && !matches("\"map\":"));
      workers[0] = launch("replacement", "worker-0", "0", NULL, shader);
    }
  }
  if (stalled) {
    partial = launch("partial", "worker-1", "1", "partial-hello", shader);
    int status;
    ASSERT(waitpid(pids[partial], &status, WUNTRACED) == pids[partial] &&
           WIFSTOPPED(status) && WSTOPSIG(status) == SIGSTOP);
  }
  if (!strcmp(name, "same-boot")) {
    expect(launch("1", "worker-1", "1", "peer-domain", shader), 2);
    wait_for("reject boot");
    ASSERT(matches("joined ") == 1 && matches("reject ") == 1);
    ASSERT(!matches("\"map\":") && !matches("\"verified\":"));
    ASSERT(occurrences("1", "welcome") == 1);
    cleanup();
    goto passed;
  }
  int missing = !strcmp(name, "missing");
  if (missing) {
    cpu_set_t available;
    ASSERT(!sched_getaffinity(0, sizeof(available), &available));
    const char *labels[] = {"no-icd", "gpu", "one-thread"};
    const char *reasons[] = {"vkCreateInstance",
                             CPU_COUNT(&available) < 4
                                 ? "assign_cpus(masks, assignment, 0)"
                                 : "physical != VK_NULL_HANDLE",
                             "workers =="};
    for (unsigned j = 0; j < 3; j++) {
      expect(launch(labels[j], "worker-5", "5", NULL, shader), 2);
      ASSERT(occurrences(labels[j], "compute rejected") == 1);
      ASSERT(occurrences(labels[j], reasons[j]) == 1);
      ASSERT(occurrences(labels[j], "worker_ready") == 1);
    }
  }
  if (rejoin) {
    expect(launch("wrong-id", "worker-0", "1", NULL, shader), 2);
    expect(launch("duplicate", "worker-0", "0", NULL, shader), 2);
    expect(launch("wrong-shader", "worker-1", "1", NULL, "-"), 2);
    ASSERT(!occurrences("wrong-shader", "compute rejected"));
    expect(launch("untrusted", "stranger", "1", NULL, shader), 2);
    ASSERT(matches("reject identity") == 1 &&
           matches("reject duplicate") == 1 && matches("reject profile") == 1 &&
           matches("reject authentication") == 1);
  }
  for (int i = 1; i < (missing ? 5 : 6); ++i) {
    char id[] = "worker-0";
    id[7] += i;
    const char *fault = NULL;
    if (i == 1) {
      if (!strcmp(name, "deadline-execute"))
        fault = "paused-expiry";
      else if (watchdog)
        fault = late ? "late-tile" : "stop-tile";
      else if (stalled)
        fault = "split-hello";
      else if (bad_map || !strcmp(name, "empty-tile") ||
               !strcmp(name, "receipt-attempt"))
        fault = name;
      else if (backpressure || resume_send)
        fault = "blocked-send";
      else if (paused)
        fault = "pause";
      else if (stale)
        fault = name;
      else if (failed)
        fault = "partial";
    }
    if (!strcmp(name, "execution-clock") && i <= 2)
      fault = "stop-tile";
    workers[i] = launch(id + 7, id, id + 7, fault, shader);
  }
  if (!strcmp(name, "empty-tile") || !strcmp(name, "receipt-attempt")) {
    expect(workers[1], 2);
    expect(server, 2);
    if (!strcmp(name, "receipt-attempt")) {
      ASSERT(occurrences("1", "changed completed tile attempt at 4") == 1);
      ASSERT(occurrences("1", "tile request changed before reap") == 1);
    } else
      ASSERT(occurrences("1", "incomplete tile exited zero") == 1);
    ASSERT(occurrences("1", "worker 1 retired after rejection map 1 offset 4") == 1 &&
           matches("terminal rejection slot 1 map 1 offset 4 attempt 0") == 1 &&
           !matches("\"map\":") && !matches("\"verified\":"));
    cleanup();
    goto passed;
  }
  if (overlong) {
    expect(server, 2);
    ASSERT(matches("extra reply data slot 0 map 1") == 1 &&
           !matches("\"verified\":") && !matches("\"map\":"));
    cleanup();
    goto passed;
  }
  if (!strncmp(name, "deadline-", 9)) {
    int execute = !strcmp(name, "deadline-execute");
    int send = !strcmp(name, "deadline-send");
    pid_t pid = pids[execute ? workers[1] : server];
    int status;
    ASSERT(waitpid(pid, &status, WUNTRACED) == pid && WIFSTOPPED(status) &&
           WSTOPSIG(status) == SIGSTOP);
    unsigned seconds = send ? 4 : 31;
    struct timespec start, end;
    ASSERT(!clock_gettime(CLOCK_MONOTONIC, &start) && !sleep(seconds) &&
           !clock_gettime(CLOCK_MONOTONIC, &end) && !kill(pid, SIGCONT));
    long long elapsed = (end.tv_sec - start.tv_sec) * 1000000000LL +
                        end.tv_nsec - start.tv_nsec;
    ASSERT(elapsed >= seconds * 1000000000LL);
    expect(server, 0);
    unsigned map = send ? 3 : 1;
    char retried[64];
    snprintf(retried, sizeof(retried), "\"map\":%u,\"tiles\":6,\"retries\":1,", map);
    ASSERT(matches(retried) == 1 &&
           matches("\"retries\":0,") == 8 && matches("\"verified\":true") == 9);
    int dropped = -1;
    for (int i = 0; i < 6; ++i) {
      char lost[64], path[4200];
      snprintf(lost, sizeof(lost), "lost %d map %u offset %d", i, map, i * 4);
      if (matches(lost)) {
        ASSERT(dropped == -1);
        dropped = i;
      }
      snprintf(path, sizeof(path), "%s/map-%u-offset-%d.tile", checkpoint, map,
               i * 4);
      ASSERT(!access(path, R_OK));
    }
    ASSERT(dropped >= 0 && matches("lost ") == 1);
    for (int i = 0; i < 6; ++i)
      expect(workers[i], i == dropped ? 2 : 0);
    if (execute)
      ASSERT(dropped == 1 && !occurrences("1", "starting stopped tile") &&
             occurrences("1", "expired before execution") == 1);
    else if (send)
      ASSERT(dropped == 5 && matches("request failed slot 5 map 3") == 1);
    else
      ASSERT(matches("expired before acceptance") == 1);
    printf("{\"pause_ms\":%lld,\"case\":\"%s\",\"lost_slot\":%d}\n",
           elapsed / 1000000, name, dropped);
    goto passed;
  }
  if (!strcmp(name, "execution-clock")) {
    expect(server, 0);
    ASSERT(matches("verified live slot") == 4 && matches("closed after") == 2);
    for (unsigned i = 0; i < 6; ++i) {
      char label[] = {(char)('0' + i), 0};
      int stopped = i == 1 || i == 2;
      expect(workers[i], stopped ? 2 : 0);
      if (stopped)
        ASSERT(occurrences(label, "tile stopped after dispatch") == 1 &&
               occurrences(label, "reaped expired tile") == 1);
    }
    goto passed;
  }
  if (!strcmp(name, "request-clock")) {
    expect(server, 0);
    ASSERT(matches("answered=0") == 4 && matches("verified idle slot") == 2);
    for (unsigned i = 0; i < 6; ++i) {
      char label[] = {(char)('0' + i), 0};
      expect(workers[i], i < 4 ? 2 : 0);
      if (i < 4)
        ASSERT(occurrences(label, i < 2 ? "lost request header" :
                                          "lost request payload") == 1);
    }
    goto passed;
  }
  if (!strcmp(name, "request-tail")) {
    expect(server, 0);
    ASSERT(matches("verified split tile slot") == 6 && matches("answered=0") == 6);
    for (unsigned i = 0; i < 6; ++i) {
      char label[] = {(char)('0' + i), 0};
      expect(workers[i], 2);
      ASSERT(occurrences(label, "rejected request trailing data") == 1);
    }
    goto passed;
  }
  if (request_test()) {
    const char *conflict[] = {"overlap", "overlap", "profile",
                              "profile", "finish",  "limit"};
    const char *malformed[] = {"stale",  "bounds", "bounds",
                               "bounds", "bounds", "profile"};
    const char **reason = !strcmp(name, "requests") ? conflict : malformed;
    expect(server, 0);
    ASSERT(matches("verified 41 generated tiles") == 1 &&
           matches("answered=0") == 6);
    for (unsigned i = 0; i < 6; ++i) {
      char label[] = {(char)('0' + i), 0}, expected[64];
      expect(workers[i], 2);
      snprintf(expected, sizeof(expected), "rejected request %s", reason[i]);
      ASSERT(occurrences(label, expected) == 1);
    }
    goto passed;
  }
  if (vacant) {
    expect(server, 2);
    ASSERT(matches("joined ") == 6 &&
           matches("disconnected 0 after map 0") == 1 && !matches("\"map\":") &&
           matches("pool stopped at !initial"));
    for (unsigned i = 1; i < 6; i++)
      expect(workers[i], 2);
    goto passed;
  }
  if (missing) {
    expect(server, 2);
    ASSERT(matches("joined ") == 5 && !matches("joined 5") &&
           !matches("\"map\":") && matches("pool stopped at !initial"));
    for (unsigned i = 0; i < 5; i++)
      expect(workers[i], 2);
    goto passed;
  }
  if (stalled) {
    wait_for("joined 5 after map 0");
    for (int i = 0; i < 2; i++)
      expect_eof(silent[i], 1000);
    ASSERT(!kill(pids[partial], SIGCONT));
    expect(partial, 0);
    ASSERT(occurrences("partial", "partial hello closed before welcome") == 1);
    ASSERT(matches("joined ") == 6 && matches("reject duplicate") == 0);
    ASSERT(matches("admission map=0 rejected=0 capacity=0 incomplete=3") == 1);
  }
  if (!strcmp(name, "job-seed") || !strcmp(name, "job-resume")) {
    if (!strcmp(name, "job-seed"))
      check_fresh_claim(server);
    expect(server, 0);
    ASSERT(matches("adjacent buffers verified") == 1);
    for (int i = 0; i < 6; ++i)
      expect(workers[i], 0);
    goto passed;
  }
  if (!strncmp(name, "job-", 4)) {
    expect(server, 2);
    ASSERT(matches("joined ") == 6 && !matches("\"resume\":") &&
           !matches("adjacent buffers verified") &&
           matches("restore output untouched") == 1);
    ASSERT(matches(!strcmp(name, "job-cross") ? "checkpoint rejected digest map-"
                                               : "checkpoint rejected private_record") == 1);
    cleanup();
    goto passed;
  }
  if (!strncmp(name, "shift", 5)) {
    unsigned adjacent = !strcmp(name, "shift24") || !strcmp(name, "shift-24");
    expect(server, adjacent ? 0 : 2);
    ASSERT(matches("joined ") == 6);
    ASSERT(matches("adjacent buffers verified") == adjacent);
    ASSERT(matches("pool_buffers_valid(") == !adjacent);
    ASSERT(matches("\"resume\":") == adjacent);
    ASSERT(matches("\"map\":") == adjacent && !matches("buffer corruption"));
    if (!strcmp(name, "shift24"))
      ASSERT(matches("\"resume\":1,\"restored\":0,\"pending\":6") == 1);
    if (adjacent)
      for (int i = 0; i < 6; ++i)
        expect(workers[i], 0);
    else
      cleanup();
    goto passed;
  }
  if (!strcmp(name, "wrong-restored")) {
    expect(server, 2);
    ASSERT(matches("checkpoint rejected computation map-") == 1 &&
           !matches("verified"));
    cleanup();
    goto passed;
  }
  if (bad_map) {
    char tile[512], reason[128];
    unsigned offset = bad_map == 5 ? 8193 : 4;
    snprintf(reason, sizeof(reason),
             "invalid result slot 1 map %u offset %u attempt 0", bad_map,
             offset);
    ASSERT(snprintf(tile, sizeof(tile), "%s/map-%u-offset-%u.tile", checkpoint,
                    bad_map, offset) < (int)sizeof(tile));
    int status;
    ASSERT(waitpid(pids[server], &status, 0) == pids[server]);
    pids[server] = 0;
    int saved = !access(tile, F_OK), error = errno;
    fprintf(stderr, "%s bad tile saved=%d\n", name, saved);
    ASSERT(!saved && error == ENOENT);
    ASSERT(WIFEXITED(status) && WEXITSTATUS(status) == 2 &&
           matches(reason) == 1 && matches("\"verified\":") == bad_map - 1);
    cleanup();
    goto passed;
  }
  if (!strcmp(name, "crash")) {
    expect(server, 137);
    ASSERT(matches("\"pending\":0") == 3);
    ASSERT(matches("\"verified\":true") == 4 && matches("\"resume\":5,") == 1);
    cleanup();
    goto passed;
  }
  if (!strcmp(name, "corrupt") || !strcmp(name, "changed") ||
      !strcmp(name, "repinned")) {
    expect(server, 2);
    ASSERT(matches("checkpoint rejected digest map-") == 1 && !matches("verified"));
    cleanup();
    goto passed;
  }
  if (!strcmp(name, "storage")) {
    expect(server, 2);
    char expected[64];
    snprintf(expected, sizeof(expected), "checkpoint write failed errno %d",
             EFBIG);
    ASSERT(matches("checkpoint rejected slot ") == 1 && matches(expected) == 1 &&
           matches("\"verified\":true") == 3);
    cleanup();
    goto passed;
  }
  if (stale) {
    expect(server, 2);
    ASSERT(matches(!strcmp(name, "bad-status") ? "invalid status slot 1 map 5"
                                               : "mismatched reply slot 1 map 5") &&
           matches("\"verified\":true") == 4);
    cleanup();
  } else {
    if (paused || resume_send) {
      int status;
      ASSERT(waitpid(pids[workers[1]], &status, WUNTRACED) ==
                 pids[workers[1]] &&
             WIFSTOPPED(status));
      if (resume_send) {
        wait_for("sending at 23 completed tiles");
        ASSERT(!kill(pids[workers[1]], SIGCONT));
      }
    } else if (failed)
      expect(workers[1], 137);
    int blocked = !strcmp(name, "stalled-rejoin") ? silent_client() : -1;
    if (rejoin) {
      int replay = !strcmp(name, "stale-rejoin");
      workers[1] = launch("replacement", "worker-1", "1", replay ? name : NULL,
                          shader);
      if (replay) {
        expect(server, 2);
        ASSERT(matches("lost 1 map 5 offset 8193") == 1 &&
               matches("\"map\":5,\"tiles\":24,\"retries\":1,") == 1 &&
               matches("joined 1 after map 5") == 1 &&
               occurrences("replacement", "replacement replies as map 5") == 1 &&
               matches("mismatched reply slot 1 map 6 offset 8193 attempt 0") == 1 &&
               matches("pending map output untouched") == 1 &&
               matches("\"verified\":true") == 5 && !matches("\"map\":6,"));
        cleanup();
        goto passed;
      }
    }
    if (blocked >= 0) {
      wait_for("joined 1 after map 5");
      expect_eof(blocked, 1000);
      wait_for("admission map=5 rejected=0 capacity=0 incomplete=1");
    }
    if (!strcmp(name, "wrong-program")) {
      expect(server, 2);
      ASSERT(matches("invalid result slot ") == 1 &&
             matches(" map 2 offset ") == 1 &&
             matches("\"pixels\":196608,\"capped\":44979,\"errors\":0,"
                     "\"verified\":true") == 1 &&
             !matches("\"map\":2,") && !matches("\"stage\":\"compute\""));
      cleanup();
      goto passed;
    }
    expect(server, 0);
    if (paused) {
      ASSERT(!kill(pids[workers[1]], SIGKILL));
      expect(workers[1], 137);
      ASSERT(matches(
                 backpressure
                     ? "request failed slot 1 map 5 at 23 completed tiles"
                     : "discarded 16406 partial bytes at 23 completed tiles") ==
             1);
    }
    for (int i = 0; i < 6; ++i)
      if (!failed || i != 1 || rejoin)
        expect(workers[i], 0);
    if (!strcmp(name, "field")) {
      ASSERT(matches("\"field\":\"mandelbrot\"") == 2);
      ASSERT(matches("\"pixels\":196608,\"capped\":44979,\"errors\":0,"
                     "\"verified\":true") == 2);
      ASSERT(matches("\"maps\":2,\"status\":0") == 1);
      verify_distribution(file, 0, 0, 2);
      goto passed;
    }
    ASSERT(matches("joined 1 after map 5") == (unsigned)rejoin);
    if (members || unsolicited || !strcmp(name, "early-loss"))
      ASSERT(matches("joined 0 after map 0") == 2 && !matches("lost "));
    ASSERT(matches("lost 1 map 5 offset 8193") == (unsigned)failed);
    ASSERT(matches("\"verified\":true") == 9 && !matches("\"verified\":false"));
    ASSERT(matches("\"maps\":9,\"status\":0") == 1);
    if (!strcmp(name, "join-limit"))
      ASSERT(matches("admission map=0 rejected=24 capacity=2 incomplete=0") ==
             1);
    if (watchdog)
      ASSERT(occurrences("1", late ? "discarded late tile"
                                   : "tile stopped after dispatch") == 1 &&
             occurrences("1", "reaped expired tile") == 1);
    verify_distribution(file, failed || watchdog, rejoin || watchdog, 9);
    if (!strcmp(name, "resume"))
      ASSERT(matches("\"resume\":5,\"restored\":3,\"pending\":21") == 1);
  }
passed:
  children = 0;
  printf("{\"scenario\":\"%s\",\"passed\":true}\n", name);
  fflush(stdout);
}
static void flip_word(const char *name) {
  char path[4200];
  snprintf(path, sizeof(path), "%s/%s", checkpoint, name);
  FILE *f = fopen(path, "r+b");
  ASSERT(f && !fseek(f, 32, SEEK_SET));
  int c = fgetc(f);
  ASSERT(c != EOF && !fseek(f, 32, SEEK_SET) && fputc(c ^ 1, f) != EOF &&
         !fclose(f));
}
static void read_job_id(char id[65]) {
  char file[100], line[256];
  snprintf(file, sizeof(file), "%s-root.log", scenario);
  FILE *f = fopen(file, "r");
  ASSERT(f && matches("\"checkpoint_job\"") == 1);
  int length = 0;
  while (fgets(line, sizeof(line), f)) {
    if (sscanf(line, "{\"checkpoint_job\":\"%64[0-9a-f]\"}%n", id, &length) == 1)
      break;
  }
  ASSERT(length && strlen(id) == 64 && line[length] == '\n' && !fclose(f));
}

// Only mutate disposable fixtures in a fresh subdirectory. Use ordinary
// files for the preceding credentials so each loader reaches its own guard.
static void credential_inputs(void) {
  const char *leaf[] = {"ca.pem", "cert.pem", "key.pem"};
  const char *reason[] = {"S_ISREG", "fd >= 0", "S_ISREG"};
  char dir[4096];
  ASSERT(snprintf(dir, sizeof(dir), "%s/invalid-tls", keys) < (int)sizeof(dir));
  ASSERT(!mkdir(dir, 0700));
  scenario = "credential-input";
  for (unsigned role = 0; role < 2; ++role) {
    const char *id = role ? "worker-1" : "coordinator";
    for (unsigned field = 0; field < 3; ++field) {
      char path[4096], source[4096], target[80];
      ASSERT(snprintf(path, sizeof(path), "%s/%s", dir, leaf[field]) <
             (int)sizeof(path));
      ASSERT(snprintf(source, sizeof(source), "%s/%s/%s", keys, id,
                      leaf[field]) < (int)sizeof(source));
      snprintf(target, sizeof(target), "../%s/%s", id, leaf[field]);
      for (unsigned kind = 0; kind < 3; ++kind) {
        if (!kind)
          ASSERT(!mkfifo(path, 0600));
        else if (kind == 1)
          ASSERT(!symlink(target, path));
        else
          ASSERT(!mkdir(path, 0700));
        char label[64];
        snprintf(label, sizeof(label), "%s-%s-%u", id, leaf[field], kind);
        expect(launch(label, "invalid-tls", role ? "1" : NULL, NULL, "-"), 2);
        ASSERT(!occurrences(label, "\"port\":") &&
               occurrences(label, reason[kind]) == 1);
        ASSERT(!remove(path));
        printf("{\"credential_rejected\":\"%s\",\"before_socket\":true}\n", label);
      }
      if (field < 2)
        ASSERT(!link(source, path));
    }
    for (unsigned field = 0; field < 2; ++field) {
      char path[4096];
      ASSERT(snprintf(path, sizeof(path), "%s/%s", dir, leaf[field]) <
             (int)sizeof(path));
      ASSERT(!unlink(path));
    }
  }
  ASSERT(!rmdir(dir));
  children = 0;
  puts("{\"scenario\":\"credential-input\",\"passed\":true}");
}

int main(int argc, char **argv) {
  ASSERT(argc == 4 ||
         (argc == 5 &&
          (!strcmp(argv[4], "expiry") || !strcmp(argv[4], "paused-expiry") ||
           !strcmp(argv[4], "crl-expiry") ||
           !strcmp(argv[4], "acceptance-expiry") || !strcmp(argv[4], "issuer-expiry") ||
           !strcmp(argv[4], "restore-expiry") || !strcmp(argv[4], "publication-expiry") ||
           !strcmp(argv[4], "revoke") || !strcmp(argv[4], "confirm") ||
           !strcmp(argv[4], "members") ||
           !strcmp(argv[4], "same-boot") || !strcmp(argv[4], "deadlines") ||
           !strcmp(argv[4], "buffers") || !strcmp(argv[4], "jobs") ||
           !strcmp(argv[4], "requests") ||
           !strcmp(argv[4], "timeouts"))));
  // Children redirect stdout with freopen after fork. Never let them
  // flush a copy of the previous scenario record.
  setbuf(stdout, NULL);
  shader = argv[2];
  keys = argv[3];
  atexit(cleanup);
  if (argc == 5 && !strcmp(argv[4], "jobs")) {
    bin = argv[1];
    char first[4200], tile[4200], roster[4200], other[4200];
    char first_id[65], second_id[65], resumed_id[65];
    ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/first", keys) <
           (int)sizeof(checkpoint));
    ASSERT(!mkdir(checkpoint, 0700));
    run("shift24", 0, 0);
    read_job_id(first_id);
    snprintf(first, sizeof(first), "%s/map-1-offset-0.tile", checkpoint);
    ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/second", keys) <
           (int)sizeof(checkpoint));
    ASSERT(!mkdir(checkpoint, 0700));
    expected_job = "new";
    run("job-seed", 0, 0);
    read_job_id(second_id);
    ASSERT(strcmp(first_id, second_id));
    ASSERT(matches("\"restored\":0,\"pending\":6") == 1);
    expected_job = second_id;
    checkpoint_scope = "job";
    run("roster-boot-to-job", 0, 0);
    checkpoint_scope = NULL;
    expected_job = first_id;
    run("roster-other-job", 0, 0);
    expected_job = "new";
    run("roster-already-enrolled", 0, 0);
    expected_job = "";
    run("roster-blank", 0, 0);
    expected_job = second_id + 1;
    run("roster-short", 0, 0);
    char longer[66];
    snprintf(longer, sizeof(longer), "%sx", second_id);
    expected_job = longer;
    run("roster-trailing", 0, 0);
    expected_job = second_id;
    checkpoint[0] = 0;
    run("roster-no-path", 0, 0);
    ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/empty", keys) <
           (int)sizeof(checkpoint));
    ASSERT(!mkdir(checkpoint, 0700));
    run("roster-empty", 0, 0);
    checkpoint_scope = "job";
    expected_job = NULL;
    run("roster-scope-unpinned", 0, 0);
    checkpoint_scope = "unknown";
    expected_job = "new";
    run("roster-scope-unknown", 0, 0);
    expected_job = second_id;
    checkpoint_scope = NULL;
    ASSERT(!rmdir(checkpoint));
    ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/second", keys) <
           (int)sizeof(checkpoint));
    snprintf(tile, sizeof(tile), "%s/map-1-offset-0.tile", checkpoint);
    // Offset zero is verified last, after five good tiles were staged.
    ASSERT(!renameat2(AT_FDCWD, first, AT_FDCWD, tile, RENAME_EXCHANGE));
    run("job-cross", 0, 0);
    ASSERT(!renameat2(AT_FDCWD, first, AT_FDCWD, tile, RENAME_EXCHANGE));
    snprintf(other, sizeof(other), "%s/alias", keys);
    ASSERT(!link(tile, other));
    run("job-linked", 0, 0);
    ASSERT(!unlink(other) && !chmod(tile, 0640));
    run("job-readable", 0, 0);
    ASSERT(!chmod(tile, 0600));
    snprintf(roster, sizeof(roster), "%s/members.v2", checkpoint);
    ASSERT(!link(roster, other));
    run("roster-linked", 0, 0);
    ASSERT(!unlink(other) && !chmod(roster, 0620));
    run("roster-writable", 0, 0);
    ASSERT(!chmod(roster, 0600));
    snprintf(other, sizeof(other), "%s/members.v1", checkpoint);
    ASSERT(!rename(roster, other));
    run("roster-legacy", 0, 0);
    ASSERT(!rename(other, roster));
    snprintf(other, sizeof(other), "%s/members.crl.v2", checkpoint);
    ASSERT(!mkdir(other, 0700));
    run("roster-mixed", 0, 0);
    ASSERT(!rmdir(other));
    check_recovered_claim(second_id);
    run("job-resume", 0, 0);
    read_job_id(resumed_id);
    ASSERT(!strcmp(second_id, resumed_id));
    ASSERT(matches("\"restored\":6,\"pending\":0") == 1);
    return 0;
  }
  if (argc == 5 && !strcmp(argv[4], "buffers")) {
    bin = argv[1];
    ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/job", keys) <
           (int)sizeof(checkpoint));
    ASSERT(!mkdir(checkpoint, 0700));
    const char *cases[] = {"shift24", "shift1", "shift-1", "shift23",
                           "shift-23", "shift0", "shift-24"};
    for (unsigned i = 0; i < sizeof(cases) / sizeof(cases[0]); ++i)
      run(cases[i], 0, 0);
    ASSERT(matches("\"resume\":1,\"restored\":6,\"pending\":0") == 1);
    return 0;
  }
  if (argc == 5 && !strcmp(argv[4], "deadlines")) {
    bin = argv[1];
    const char *cases[] = {"deadline-accept", "deadline-send", "deadline-execute"};
    for (unsigned i = 0; i < sizeof(cases) / sizeof(cases[0]); ++i) {
      ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/%s", keys, cases[i]) <
             (int)sizeof(checkpoint));
      ASSERT(!mkdir(checkpoint, 0700));
      run(cases[i], 0, 0);
    }
    return 0;
  }
  if (argc == 5 && !strcmp(argv[4], "confirm")) {
    bin = argv[1];
    test_confirm();
    return 0;
  }
  if (argc == 5 && !strcmp(argv[4], "revoke")) {
    bin = argv[1];
    test_revocation();
    return 0;
  }
  if (argc == 5 && strstr(argv[4], "expiry")) {
    bin = argv[1];
    if (!strcmp(argv[4], "restore-expiry")) {
      ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/job", keys) <
             (int)sizeof(checkpoint));
      ASSERT(!mkdir(checkpoint, 0700));
      run("shift24", 0, 0);
    }
    run(argv[4], 0, 0);
    return 0;
  }
  if (argc == 4 || !strcmp(argv[4], "members")) {
    bin = "./pool-net";
    shader = "./bad-four.spv";
    run("bad-four", 0, 0);
    shader = "./bad-five.spv";
    run("bad-five", 0, 0);
    shader = argv[2];
  }
  if (argc == 5 && !strcmp(argv[4], "members")) {
    bin = "./pool-net";
    run("members", 0, 0);
    run("many-server", 0, 0);
    bin = argv[1];
    run("unsolicited", 0, 0);
    run("long-result", 0, 0);
    run("long-retry", 0, 0);
    ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/job", keys) <
           (int)sizeof(checkpoint));
    ASSERT(!mkdir(checkpoint, 0700));
    // The crash fixture restores the first three maps from this run.
    run("storage", 0, 0);
    run("crash", 0, 0);
    run("new-worker", 0, 0);
    run("new-server", 0, 0);
    flip_word("members.v2");
    run("damaged-roster", 0, 0);
    flip_word("members.v2");
    char path[4200], saved[4200];
    snprintf(path, sizeof(path), "%s/members.v2", checkpoint);
    snprintf(saved, sizeof(saved), "%s/saved", keys);
    ASSERT(!rename(path, saved));
    run("missing-roster", 0, 0);
    ASSERT(!rename(saved, path));
    run("resume", 0, 0);
    return 0;
  }
  if (argc == 5 && !strcmp(argv[4], "requests")) {
    bin = argv[1];
    run("empty-probe", 0, 0);
    run("empty-tile", 0, 0);
    run("receipt-attempt", 0, 0);
    run("stale-rejoin", 1, 0);
    run("requests", 0, 0);
    run("bad-header", 0, 0);
    run("request-tail", 0, 0);
    run("welcome-tail", 0, 0);
    run("request-clock", 0, 0);
    run("execution-clock", 0, 0);
    return 0;
  }
  if (argc == 5 && !strcmp(argv[4], "timeouts")) {
    bin = argv[1];
    run("empty-probe", 0, 0);
    run("late", 0, 0);
    run("timeouts", 0, 0);
    return 0;
  }
  if (argc == 5) {
    bin = "./pool-net";
    shader = "-";
    run("exclusive", 0, 0);
    bin = "./pool-net-inject";
    run("same-boot", 0, 0);
    return 0;
  }
  bin = "./pool-field";
  run("shader-admission", 0, 0);
  shader = "./bad-pixel.spv";
  run("wrong-program", 0, 0);
  shader = "./mandelbrot.spv";
  run("field", 0, 0);
  shader = argv[2];
  bin = "./pool-net";
  char fifo[4096], link[4096];
  ASSERT(snprintf(fifo, sizeof(fifo), "%s/fifo", keys) < (int)sizeof(fifo));
  ASSERT(snprintf(link, sizeof(link), "%s/link", keys) < (int)sizeof(link));
  ASSERT(!mkfifo(fifo, 0600) && !symlink("ordinary", link));
  scenario = "shader-input";
  char *absolute = realpath(shader, NULL);
  ASSERT(absolute && !symlink(absolute, "shader-link"));
  free(absolute);
  const char *input[] = {fifo, "shader-link", "."};
  const char *reason[] = {"S_ISREG", "fd >= 0", "S_ISREG"};
  for (unsigned role = 0; role < 2; ++role) {
    for (unsigned i = 0; i < sizeof(input) / sizeof(*input); ++i) {
      char label[32];
      snprintf(label, sizeof(label), "shader-%u-%u", role, i);
      expect(launch(label, role ? "worker-1" : "coordinator", role ? "1" : NULL,
                    NULL, input[i]), 2);
      ASSERT(!occurrences(label, "\"port\":") &&
             occurrences(label, reason[i]) == 1);
      printf("{\"shader_rejected\":\"%s\",\"before_socket\":true}\n", label);
    }
  }
  ASSERT(!unlink("shader-link"));
  children = 0;
  puts("{\"scenario\":\"shader-input\",\"passed\":true}");
  credential_inputs();
  scenario = "malformed";
  const char *invalid[] = {"short", "long", "nonhex", "absent",
                           "fifo", "link", "coordinator"};
  const char *errors[] = {"a > 0", "fgetc(file) == EOF", "hi && lo",
                          "fd >= 0", "S_ISREG", "fd >= 0", "S_ISREG"};
  for (unsigned i = 0; i < sizeof(invalid) / sizeof(*invalid); i++) {
    expect(launch(invalid[i], "coordinator", NULL, NULL, shader), 2);
    ASSERT(!occurrences(invalid[i], "\"port\":") &&
           occurrences(invalid[i], errors[i]) == 1);
    printf("{\"pin_rejected\":\"%s\",\"before_listen\":true}\n", invalid[i]);
  }
  children = 0;
  puts("{\"scenario\":\"malformed\",\"passed\":true}");
  run("ordinary", 0, 0);
  run("wrong-server", 0, 0);
  bin = argv[1];
  run("probe-tail", 0, 0);
  run("requests", 0, 0);
  run("bad-header", 0, 0);
  run("request-tail", 0, 0);
  run("welcome-tail", 0, 0);
  const char *bad[] = {"wrong-compute", "wrong-cpu", "wrong-generated"};
  for (unsigned i = 0; i < 3; i++) {
    ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/%s", keys, bad[i]) <
           (int)sizeof(checkpoint));
    ASSERT(!mkdir(checkpoint, 0700));
    run(bad[i], 0, 0);
    if (!strcmp(bad[i], "wrong-compute"))
      run("wrong-restored", 0, 0);
  }
  checkpoint[0] = 0;
  run("early-loss", 0, 0);
  run("vacant", 0, 0);
  run("stalled-join", 0, 0);
  run("join-limit", 0, 0);
  run("blocked-send", 0, 0);
  run("resume-send", 0, 0);
  ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/job", keys) <
         (int)sizeof(checkpoint));
  ASSERT(!mkdir(checkpoint, 0700));
  run("storage", 0, 0);
  run("crash", 0, 0);
  run("changed", 0, 0);
  run("repinned", 0, 0);
  flip_word("map-1-offset-0.tile");
  run("corrupt", 0, 0);
  flip_word("map-1-offset-0.tile");
  run("resume", 0, 0);
  checkpoint[0] = 0;
  run("rejoin", 1, 0);
  run("stalled-rejoin", 1, 0);
  run("degraded", 0, 0);
  run("stale", 0, 1);
  run("bad-status", 0, 1);
  run("pause", 0, 0);
  bin = "./pool-net";
  run("missing", 0, 0);
  return 0;
}
