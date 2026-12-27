// SPDX-License-Identifier: BSD-2-Clause
// Linux coordinators only. The trusted issuer gives each contender a
// private directory. Never renew a grant automatically on timeout.
#pragma once
#include <arpa/inet.h>
#include <sys/wait.h>

struct start_permit {
  char job[JOB_TEXT_SIZE], epoch[33], endpoint[24];
  int directory;
};
static struct start_permit permit = {.directory = -1};

static void read_permit(const char *path) {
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
          end + 1 == st.st_size && row[end] == '\n' &&
          inet_pton(AF_INET, address, &ip) == 1 && atoi(port) > 0 &&
          atoi(port) <= 65535);
  snprintf(permit.endpoint, sizeof(permit.endpoint), "%s:%s", address, port);
}

// An uncertain response consumes the attempt. A new issuer decision
// requires an independent fence, even after a crash before TCP listen.
void checkpoint_start(bool restored) {
  if (permit.directory < 0)
    return;
  char endpoint[64];
  snprintf(endpoint, sizeof(endpoint), "--endpoints=https://%s",
           permit.endpoint);
  int in[2], out[2];
  REQUIRE(!pipe2(in, O_CLOEXEC) && !pipe2(out, O_CLOEXEC));
  pid_t child = fork();
  REQUIRE(child >= 0);
  if (!child) {
    alarm(10);
    if (fchdir(permit.directory) || dup2(in[0], 0) < 0 || dup2(out[1], 1) < 0 ||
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
  fprintf(req,
          "value(\"cm5/%s/grant\") = \"%s-%s\"\n"
          "version(\"cm5/%s/start/%s\") = \"0\"\n\n"
          "put cm5/%s/start/%s ",
          permit.job, restored ? "resume" : "new", permit.epoch, permit.job,
          permit.epoch, permit.job, permit.epoch);
  for (size_t i = 0; i < sizeof(nonce); ++i)
    fprintf(req, "%02x", (unsigned)nonce[i]);
  fprintf(req, "\n\nget cm5/%s/grant\n\n", permit.job);
  int sent = !ferror(req);
  if (fclose(req))
    sent = 0;
  char answer[128];
  size_t n = fread(answer, 1, sizeof(answer), resp);
  int complete = feof(resp) && !ferror(resp);
  fclose(resp);
  int status;
  REQUIRE(waitpid(child, &status, 0) == child);
  if (!sent || !complete || status || n != sizeof("SUCCESS\n\nOK\n") - 1 ||
      memcmp(answer, "SUCCESS\n\nOK\n", n)) {
    fprintf(stderr, "checkpoint rejected unconfirmed quorum start\n");
    exit(2);
  }
  printf("{\"started_epoch\":\"%s\"}\n", permit.epoch);
}
