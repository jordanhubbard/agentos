// SPDX-License-Identifier: BSD-2-Clause
// Included by test_network.c. Snapshot a stopped coordinator's real
// checkpoint into new inodes, outside the scope of its directory flock.
#include <dirent.h>

static void job_path(const char *name) {
  ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/%s", keys, name) <
         (int)sizeof(checkpoint));
}

static unsigned copy_job(const char *copy) {
  DIR *source = opendir(checkpoint);
  job_path(copy);
  ASSERT(source && !mkdir(checkpoint, 0700));
  int dest = open(checkpoint, O_DIRECTORY | O_CLOEXEC);
  ASSERT(dest >= 0);
  unsigned files = 0;
  struct dirent *entry;
  while ((entry = readdir(source))) {
    const char *name = entry->d_name;
    if (!strcmp(name, ".") || !strcmp(name, ".."))
      continue;
    int in = openat(dirfd(source), name, O_RDONLY | O_NOFOLLOW);
    int out = openat(dest, name, O_CREAT | O_WRONLY | O_EXCL, 0600);
    char buf[4096];
    ssize_t n;
    while ((n = read(in, buf, sizeof(buf))) > 0)
      ASSERT(write(out, buf, n) == n);
    ASSERT(!n);
    ASSERT(!close(in) && !close(out));
    files++;
  }
  ASSERT(!closedir(source) && !close(dest));
  return files;
}

static void reject_clone(const char *label) {
  unsigned other = launch(label, "coordinator", NULL, NULL, shader);
  for (int i = 0; i < 500 && !occurrences(label, "checkpoint rejected"); i++) {
    ASSERT(!occurrences(label, "\"port\":"));
    usleep(10000);
  }
  expect(other, 2);
  ASSERT(occurrences(label, "checkpoint rejected job already active") == 1 &&
         !occurrences(label, "\"port\":"));
}

// A fresh job must hold the claim before its first result is published.
static void check_fresh_claim(unsigned owner) {
  int status;
  ASSERT(waitpid(pids[owner], &status, WUNTRACED) == pids[owner] &&
         WIFSTOPPED(status) && WSTOPSIG(status) == SIGSTOP);
  // One roster and five saved tiles before accepting the sixth.
  ASSERT(copy_job("clone") == 6);
  expected_job = NULL;
  reject_clone("automatic");
  job_path("second");
  ASSERT(!kill(pids[owner], SIGCONT));
}

// A recovered snapshot must exclude the original even with its correct ID.
// A distinct job can run concurrently. SIGKILL must release both claims.
static void check_recovered_claim(const char *id) {
  scenario = "job-owner";
  expected_job = id;
  job_path("clone");
  unsigned owner = launch("copy", "coordinator", NULL, NULL, shader);
  wait_label("copy", "\"port\":");
  job_path("second");
  reject_clone("pinned");
  expected_job = NULL;
  job_path("first");
  unsigned independent = launch("independent", "coordinator", NULL, NULL, shader);
  wait_label("independent", "\"port\":");
  ASSERT(!kill(pids[independent], SIGKILL) && !kill(pids[owner], SIGKILL));
  expect(independent, 137);
  expect(owner, 137);
  children = 0;
  job_path("second");
  expected_job = id;
  puts("{\"scenario\":\"job-owner\",\"passed\":true}");
}
