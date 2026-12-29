// SPDX-License-Identifier: BSD-2-Clause
// Linux pool supervisors. The trusted issuer gives each contender a
// private directory. Never renew a grant automatically on timeout.
#pragma once
#include <arpa/inet.h>
#include <signal.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <time.h>

struct start_permit {
  const char *coordinator;
  const char *worker_job;
  bool consumed;
  char job[JOB_TEXT_SIZE], epoch[33], endpoint[24];
  char policy[sizeof("-lists-") + 64 + 1 + 64];
  int directory;
};
static struct start_permit permit = {.directory = -1};

static char *policy_hex(char *out, const struct crl_revision *list) {
  for (size_t i = 0; i < sizeof(list->hash); ++i)
    snprintf(out + 2 * i, 3, "%02x", (unsigned)list->hash[i]);
  return out + 2 * sizeof(list->hash);
}

static void read_permit(const char *path, const struct crl_revision *revision,
                        const struct crl_revision *local,
                        const struct crl_revision *received) {
  struct stat st;
  permit.directory =
      open(path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
  REQUIRE(permit.directory >= 0 && !fstat(permit.directory, &st) &&
          st.st_uid == geteuid() && !(st.st_mode & 077));
  int fd = openat(permit.directory, "grant",
                  O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
  char row[128];
  REQUIRE(fd >= 0 && !fstat(fd, &st) && S_ISREG(st.st_mode) && st.st_size > 0 &&
          st.st_size < (off_t)sizeof(row) &&
          read(fd, row, sizeof(row)) == st.st_size && !close(fd));
  row[st.st_size] = 0;
  char address[16], port[6];
  struct in_addr ip;
  int end = 0;
  REQUIRE(sscanf(row, "%64[0-9a-f] %32[0-9a-f] %15[0-9.]:%5[0-9]%n", permit.job,
                 permit.epoch, address, port, &end) == 4 &&
          strlen(permit.job) == 64 && strlen(permit.epoch) == 32 &&
          row[64] == ' ' && row[97] == ' ' &&
          end == 99 + (int)strlen(address) + (int)strlen(port) &&
          inet_pton(AF_INET, address, &ip) == 1 && atoi(port) > 0 &&
          atoi(port) <= 65535);
  // The local selector contains no digest. Use only the authenticated
  // in-memory snapshot, even if the DER file changes during startup.
  if (end + 7 == st.st_size && !memcmp(row + end, " lists\n", 7)) {
    REQUIRE(permit.worker_job && local && local->number && received &&
            received->number);
    memcpy(permit.policy, "-lists-", 7);
    char *separator = policy_hex(permit.policy + 7, local);
    *separator = '-';
    policy_hex(separator + 1, received);
  } else if (end + 1 != st.st_size) {
    REQUIRE(revision && revision->number && end + 5 == st.st_size &&
            !memcmp(row + end, " crl\n", 5));
    memcpy(permit.policy, "-crl-", 5);
    policy_hex(permit.policy + 5, revision);
  } else {
    REQUIRE(row[end] == '\n');
  }
#ifdef CM5_PINNED_V4
  // A backup can contain both an old selector and an old issuer grant.
  // Reject unbound profiles locally before invoking the quorum client.
  if (!permit.policy[0]) {
    fprintf(stderr, "pinned list selector required\n");
    exit(2);
  }
#endif
  snprintf(permit.endpoint, sizeof(permit.endpoint), "%s:%s", address, port);
}

static int64_t permit_ms(void) {
  struct timespec ts;
  REQUIRE(!clock_gettime(CLOCK_MONOTONIC, &ts));
  return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

// The expected response fits in an empty pipe. Wait for exit before
// parsing it. A stopped client cannot enforce its own alarm or timeout.
static bool permit_finished(pid_t child, int64_t until) {
  int status;
  for (;;) {
    pid_t rc = waitpid(child, &status, WNOHANG);
    if (rc == child)
      return !status && permit_ms() < until;
    REQUIRE(!rc || errno == EINTR);
    if (permit_ms() >= until)
      break;
    usleep(10000);
  }
  REQUIRE(!kill(child, SIGKILL) || errno == ESRCH);
  pid_t rc;
  do {
    rc = waitpid(child, &status, 0);
  } while (rc < 0 && errno == EINTR);
  REQUIRE(rc == child);
  fprintf(stderr, "quorum client timed out and reaped\n");
  return false;
}

// An uncertain response consumes the attempt. A new issuer decision
// requires an independent fence, even after a crash before TCP listen.
static void consume_start(const char *scope, const char *mode) {
  char endpoint[64];
  snprintf(endpoint, sizeof(endpoint), "--endpoints=https://%s",
           permit.endpoint);
  int in[2], out[2];
  REQUIRE(!pipe2(in, O_CLOEXEC) && !pipe2(out, O_CLOEXEC));
  pid_t parent = getpid();
  int64_t until = permit_ms() + 10000;
  pid_t child = fork();
  REQUIRE(child >= 0);
  if (!child) {
    if (prctl(PR_SET_PDEATHSIG, SIGKILL) || getppid() != parent ||
        fchdir(permit.directory) || dup2(in[0], 0) < 0 || dup2(out[1], 1) < 0 ||
        close_range(3, ~0U, 0))
      _exit(126);
    char *env[] = {"ETCDCTL_API=3", NULL};
    execle("./etcdctl", "etcdctl", endpoint, "--command-timeout=6s",
           "--insecure-transport=false", "--cacert=member.crt",
           "--cert=client.crt", "--key=client.key", "txn", (char *)NULL, env);
    _exit(127);
  }
  close(in[0]);
  close(out[1]);
  FILE *req = fdopen(in[1], "w"), *resp = fdopen(out[0], "r");
  REQUIRE(req && resp);
  unsigned char nonce[16];
  REQUIRE(RAND_bytes(nonce, sizeof(nonce)) == 1);
  char grant[320];
  int size;
  bool confirm = getenv("CM5_FINISH_ACK") != NULL;
  if (permit.worker_job)
    size = snprintf(grant, sizeof(grant), "worker-v%d-%s-%s-%s%s",
                    confirm ? 4 : 3, permit.epoch,
                    permit.coordinator, permit.worker_job, permit.policy);
  else if (permit.coordinator)
    size = snprintf(grant, sizeof(grant), "worker-v2-%s-%s", permit.epoch,
                    permit.coordinator);
  else
    size = snprintf(grant, sizeof(grant), "%s%s-%s%s", mode,
                    confirm ? "-v4" : "", permit.epoch, permit.policy);
  REQUIRE(size > 0 && (size_t)size < sizeof(grant));
  fprintf(req,
          "value(\"cm5/%s/grant\") = \"%s\"\n"
          "version(\"cm5/%s/start/%s\") = \"0\"\n\n"
          "put cm5/%s/start/%s ",
          scope, grant, scope, permit.epoch, scope, permit.epoch);
  for (size_t i = 0; i < sizeof(nonce); ++i)
    fprintf(req, "%02x", (unsigned)nonce[i]);
  fprintf(req, "\n\nget cm5/%s/grant\n\n", scope);
  int sent = !ferror(req);
  if (fclose(req))
    sent = 0;
  bool finished = permit_finished(child, until);
  REQUIRE(!fcntl(out[0], F_SETFL, O_NONBLOCK));
  // On a spent worker grant the failure branch echoes the full value.
  char answer[512];
  size_t n = fread(answer, 1, sizeof(answer), resp);
  int complete = feof(resp) && !ferror(resp);
  fclose(resp);
  if (!sent || !finished || !complete || n != sizeof("SUCCESS\n\nOK\n") - 1 ||
      memcmp(answer, "SUCCESS\n\nOK\n", n)) {
    // A failed compare with the requested grant still current means the
    // other compare (unused start key) failed in that same transaction.
    // An incomplete response or a transport error cannot prove contention.
    if (sent && finished && complete && !strcmp(mode, "worker")) {
      char denied[sizeof(answer)];
      int len = snprintf(denied, sizeof(denied),
                         "FAILURE\n\ncm5/%s/grant\n%s\n", scope, grant);
      if (len > 0 && (size_t)len < sizeof(denied) && n == (size_t)len &&
          !memcmp(answer, denied, n)) {
        fprintf(stderr, "worker start already consumed\n");
        exit(2);
      }
    }
    fprintf(stderr, "%s rejected unconfirmed quorum start\n",
            !strcmp(mode, "worker") ? "worker" : "checkpoint");
    exit(2);
  }
  permit.consumed = true;
  printf("{\"started_epoch\":\"%s\"}\n", permit.epoch);
}

void checkpoint_start(bool restored) {
  if (permit.directory >= 0)
    consume_start(permit.job, restored ? "resume" : "new");
}
