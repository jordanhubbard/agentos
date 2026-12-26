// SPDX-License-Identifier: BSD-2-Clause
#define _GNU_SOURCE
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <unistd.h>

static pid_t pids[20];
static unsigned children;
static const char *bin, *shader, *keys, *scenario;
static char port[12];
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
    if (fault)
      setenv("CM5_SUPERVISOR_FAULT", fault, 1);
    if (!strcmp(label, "no-icd") || !strcmp(program, "-"))
      ASSERT(!setenv("VK_DRIVER_FILES", "/dev/null", 1));
    if (!strcmp(label, "one-thread"))
      ASSERT(!setenv("OMP_THREAD_LIMIT", "1", 1));
    execl(bin, bin, slot ? "worker" : "coordinator", "127.0.0.1",
          slot ? port : "0", path, !strcmp(label, "gpu") ? "v3dv" : "software",
          program, slot, (char *)NULL);
    _exit(97);
  }
  pids[children] = pid;
  return children++;
}

static void expect(unsigned i, int code) {
  int status;
  ASSERT(pids[i] > 0 && waitpid(pids[i], &status, 0) == pids[i]);
  pids[i] = 0;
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
static void wait_for(const char *needle) {
  for (int i = 0; i < 500; i++) {
    if (matches(needle))
      return;
    usleep(10000);
  }
  ASSERT(matches(needle));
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
    for (unsigned i = 0; i < 6; ++i) {
      int absent = failed && i == 1 && (map == 5 || (map > 5 && !rejoin));
      ASSERT(c[i] <= tiles && (c[i] == 0) == absent);
      total += c[i];
    }
    ASSERT(total == tiles);
    ++seen;
  }
  fclose(f);
  ASSERT(seen == maps);
}

static void run(const char *name, int rejoin, int stale) {
  scenario = name;
  int wrong = !strcmp(name, "wrong-server");
  int paused = !strcmp(name, "pause");
  int failed = paused || rejoin || !strcmp(name, "degraded");
  char file[100];
  snprintf(file, sizeof(file), "%s-root.log", name);
  ASSERT(!unlink(file) || errno == ENOENT);
  unsigned server =
      launch("root", wrong ? "worker-0" : "coordinator", NULL, NULL, shader);
  wait_for("\"port\":");
  FILE *f = fopen(file, "r");
  ASSERT(f && fscanf(f, "{\"port\":%5[0-9]", port) == 1);
  fclose(f);
  unsigned workers[6];
  workers[0] = launch("0", "worker-0", "0", NULL, shader);
  if (wrong) {
    expect(workers[0], 2);
    wait_for("reject authentication");
    ASSERT(!matches("joined"));
    cleanup();
    goto passed;
  }
  wait_for("joined 0 after map 0");
  int missing = !strcmp(name, "missing");
  if (missing) {
    const char *labels[] = {"no-icd", "gpu", "one-thread"};
    const char *reasons[] = {"vkCreateInstance", "physical != VK_NULL_HANDLE",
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
    workers[i] = launch(id + 7, id, id + 7,
                        i == 1 ? (paused   ? "pause"
                                  : stale  ? "stale"
                                  : failed ? "partial"
                                           : NULL)
                               : NULL,
                        shader);
  }
  if (missing) {
    expect(server, 2);
    ASSERT(matches("joined ") == 5 && !matches("joined 5") &&
           !matches("\"map\":") && matches("pool stopped at !initial"));
    for (unsigned i = 0; i < 5; i++)
      expect(workers[i], 2);
    goto passed;
  }
  if (stale) {
    expect(server, 2);
    ASSERT(matches("pool stopped at !memcmp") &&
           matches("\"verified\":true") == 4);
    cleanup();
  } else {
    if (paused) {
      int status;
      ASSERT(waitpid(pids[workers[1]], &status, WUNTRACED) ==
                 pids[workers[1]] &&
             WIFSTOPPED(status));
    } else if (failed)
      expect(workers[1], 137);
    if (rejoin)
      workers[1] = launch("replacement", "worker-1", "1", NULL, shader);
    int mismatch = !strcmp(name, "wrong-program");
    expect(server, mismatch);
    if (paused) {
      ASSERT(!kill(pids[workers[1]], SIGKILL));
      expect(workers[1], 137);
      ASSERT(matches("discarded 16406 partial bytes at 23 completed tiles") ==
             1);
    }
    for (int i = 0; i < 6; ++i)
      if (!failed || i != 1 || rejoin)
        expect(workers[i], 0);
    if (mismatch || !strcmp(name, "field")) {
      ASSERT(matches("\"field\":\"mandelbrot\"") == 2);
      ASSERT(matches("\"pixels\":196608,\"capped\":44979,\"errors\":0") ==
             (mismatch ? 1u : 2u));
      ASSERT(matches("\"stage\":\"compute\",\"pixels\":196608,\"capped\":0,"
                     "\"errors\":196608,\"verified\":false") ==
             (unsigned)mismatch);
      ASSERT(matches("\"verified\":true") == (mismatch ? 1u : 2u));
      ASSERT(matches("\"verified\":false") == (unsigned)mismatch);
      ASSERT(matches(mismatch ? "\"maps\":2,\"status\":1"
                              : "\"maps\":2,\"status\":0") == 1);
      verify_distribution(file, 0, 0, 2);
      goto passed;
    }
    ASSERT(matches("joined 1 after map 5") == (unsigned)rejoin);
    ASSERT(matches("lost 1 map 5 offset 8193") == (unsigned)failed);
    ASSERT(matches("\"verified\":true") == 9 && !matches("\"verified\":false"));
    ASSERT(matches("\"maps\":9,\"status\":0") == 1);
    verify_distribution(file, failed, rejoin, 9);
  }
passed:
  children = 0;
  printf("{\"scenario\":\"%s\",\"passed\":true}\n", name);
  fflush(stdout);
}
int main(int argc, char **argv) {
  ASSERT(argc == 4);
  shader = argv[2];
  keys = argv[3];
  atexit(cleanup);
  bin = "./pool-field";
  run("wrong-program", 0, 0);
  shader = "./mandelbrot.spv";
  run("field", 0, 0);
  shader = argv[2];
  bin = "./pool-net";
  run("ordinary", 0, 0);
  run("wrong-server", 0, 0);
  run("missing", 0, 0);
  bin = argv[1];
  run("rejoin", 1, 0);
  run("degraded", 0, 0);
  run("stale", 0, 1);
  run("pause", 0, 0);
  return 0;
}
