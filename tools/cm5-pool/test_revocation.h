// SPDX-License-Identifier: BSD-2-Clause
// Test CA and all mutable files live in the private mktemp directory.
static void install_list(const char *source) {
  char live[4096], tmp[4096], from[4096];
  ASSERT(snprintf(live, sizeof(live), "%s/live.der", keys) < (int)sizeof(live));
  if (!strcmp(source, "missing")) {
    ASSERT(!unlink(live));
    return;
  }
  ASSERT(snprintf(tmp, sizeof(tmp), "%s/new.der", keys) < (int)sizeof(tmp));
  ASSERT(snprintf(from, sizeof(from), "%s/%s.der", keys, source) <
         (int)sizeof(from));
  ASSERT(!link(from, tmp) && !rename(tmp, live));
  // rename is a no-op if both names already denote the same inode.
  ASSERT(!unlink(tmp) || errno == ENOENT);
}

static void crl_case(const char *name, const char *initial,
                     const char *update) {
  scenario = name;
  install_list(initial);
  char file[100];
  snprintf(file, sizeof(file), "%s-root.log", name);
  ASSERT(!unlink(file) || errno == ENOENT);
  unsigned server = launch("root", "coordinator", NULL, NULL, shader);
  if (!update) {
    expect(server, 2);
    int policy = !checkpoint[0] || !strcmp(name, "crl-local-start") ||
                 !strcmp(name, "crl-state-deny") ||
                 !strcmp(name, "crl-local-expired") ||
                 !strcmp(name, "crl-local-foreign");
    ASSERT(!matches("\"port\":") &&
           matches(policy ? "revocation policy denied" : "checkpoint rejected"));
    goto passed;
  }
  wait_for("\"port\":");
  FILE *f = fopen(file, "r");
  ASSERT(f && fscanf(f, "{\"port\":%5[0-9]", port) == 1 && !fclose(f));
  int worker = !strcmp(name, "crl-worker");
  int accept = acceptance_test();
  int resume = !strcmp(name, "crl-resume") || !strcmp(name, "crl-state-resume");
  int restore = !strcmp(name, "crl-restore") || !strcmp(name, "crl-local-live");
  int success = worker || resume || !strcmp(name, "crl-refresh") ||
                !strcmp(name, "crl-local-seed") || !strcmp(name, "crl-state-seed");
  unsigned slots[6];
  slots[0] =
      launch("0", "worker-0", "0", worker ? "paused-expiry" : NULL, shader);
  if (!strcmp(name, "crl-mixed") || !strcmp(name, "crl-admission")) {
    expect(slots[0], 2);
    wait_for(!strcmp(name, "crl-mixed") ? "reject profile"
                                        : "reject revocation");
    ASSERT(!matches("joined ") && !matches("\"map\":"));
    cleanup();
    goto passed;
  }
  wait_for("joined 0 after map 0");
  if (!worker && !accept && !restore)
    install_list(update);
  for (unsigned i = 1; i < 6; ++i) {
    char id[] = "worker-0";
    id[7] += i;
    slots[i] = launch(id + 7, id, id + 7, NULL, shader);
  }
  if (worker || accept || restore) {
    pid_t pid = pids[worker ? slots[0] : server];
    int status;
    ASSERT(waitpid(pid, &status, WUNTRACED) == pid && WIFSTOPPED(status));
    install_list(update);
    ASSERT(!kill(pid, SIGCONT));
  }
  expect(server, success ? 0 : 2);
  if (success) {
    if (resume)
      ASSERT(matches("\"pending\":0") == 9);
    for (unsigned i = 0; i < 6; ++i)
      expect(slots[i], worker && !i ? 2 : 0);
    ASSERT(matches("\"verified\":true") == 9 &&
           matches("\"retries\":1,") == (unsigned)worker);
    if (worker)
      ASSERT(occurrences("0", "revocation policy denied before execution"));
  } else if (restore) {
    ASSERT(matches("paused during restored tile verification") == 1);
    ASSERT(matches("revocation policy denied before restore") == 1);
    ASSERT(!matches("\"resume\":") && !matches("\"map\":") &&
           !matches("\"verified\":"));
    cleanup();
  } else {
    ASSERT(!matches("\"map\":") &&
           matches(accept ? "revocation policy denied before acceptance"
                          : "revocation policy denied before dispatch"));
    cleanup();
  }
passed:
  children = 0;
  printf("{\"scenario\":\"%s\",\"passed\":true}\n", name);
}

static void test_external_state(void) {
  char state[4096], id[65];
  ASSERT(snprintf(state, sizeof(state), "%s/state", keys) < (int)sizeof(state));
  ASSERT(!mkdir(state, 0700));
  policy_state = state;
  expected_job = "new";
  job_path("anchored");
  ASSERT(!mkdir(checkpoint, 0700));
  crl_case("crl-state-seed", "current", "current");
  read_job_id(id);
  expected_job = id;
  ASSERT(copy_job("snapshot") == 163); // roster, 18 short and 144 long tiles
  char pending[4200], other[4200], file[4200];
  snprintf(pending, sizeof(pending), "%s/crl.pending", state);
  snprintf(file, sizeof(file), "%s/crl.v2", state);
  snprintf(other, sizeof(other), "%s/alternate", keys);
  policy_state = NULL;
  crl_case("crl-state-omitted", "current", NULL);
  policy_state = checkpoint;
  crl_case("crl-state-alias", "current", NULL);
  policy_state = other;
  crl_case("crl-state-missing", "current", NULL);
  ASSERT(!symlink(state, other));
  crl_case("crl-state-link", "current", NULL);
  ASSERT(!unlink(other) && !mkdir(other, 0700));
  crl_case("crl-state-empty", "current", NULL);
  policy_state = state;
  ASSERT(!chmod(state, 0750));
  crl_case("crl-state-public", "current", NULL);
  ASSERT(!chmod(state, 0700));
  int held = open(state, O_DIRECTORY | O_CLOEXEC);
  ASSERT(held >= 0 && !flock(held, LOCK_EX | LOCK_NB));
  crl_case("crl-state-busy", "current", NULL);
  ASSERT(!close(held));
  ASSERT(!mkdir(pending, 0700));
  crl_case("crl-state-interrupted", "current", NULL);
  ASSERT(!rmdir(pending));
  crl_case("crl-state-conflict", "conflict", NULL);
  ASSERT(matches("current->hash, saved.hash") == 1);
  expected_job = NULL;
  crl_case("crl-state-unpinned", "current", NULL);
  expected_job = "new";
  job_path("unused");
  ASSERT(!mkdir(checkpoint, 0700));
  crl_case("crl-state-occupied", "current", NULL);
  ASSERT(!rmdir(checkpoint));
  // Swap in an intact record for a different job, then restore it.
  char foreign[4200];
  snprintf(foreign, sizeof(foreign), "%s/job/crl.v2", keys);
  ASSERT(!renameat2(AT_FDCWD, file, AT_FDCWD, foreign, RENAME_EXCHANGE));
  job_path("snapshot");
  expected_job = id;
  crl_case("crl-state-foreign", "local", NULL);
  ASSERT(matches("memcmp(sum, stored") == 1);
  ASSERT(!renameat2(AT_FDCWD, file, AT_FDCWD, foreign, RENAME_EXCHANGE));
  crl_case("crl-state-resume", "fresh", "fresh");
  job_path("anchored");
  crl_case("crl-state-pre-withdrawal", "current", NULL);
  ASSERT(matches("current->number >= saved.number") == 1);
  crl_case("crl-state-deny", "local", NULL);
  job_path("snapshot");
  crl_case("crl-state-rollback", "fresh", NULL);
  ASSERT(matches("current->number >= saved.number") == 1);
  expected_job = policy_state = NULL;
}

static void test_revocation(void) {
  crl_case("crl-accept", "current", "revoked");
  crl_case("crl-rollback", "current", "old");
  crl_case("crl-conflict", "current", "conflict");
  crl_case("crl-missing", "current", "missing");
  crl_case("crl-dispatch", "current", "revoked");
  crl_case("crl-worker", "current", "revoked");
  crl_case("crl-admission", "revoked", "");
  crl_case("crl-mixed", "current", "");
  crl_case("crl-expired", "expired", NULL);
  crl_case("crl-foreign", "foreign", NULL);
  crl_case("crl-trailing", "trailing", NULL);
  ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/job", keys) <
         (int)sizeof(checkpoint));
  ASSERT(!mkdir(checkpoint, 0700));
  crl_case("crl-refresh", "current", "fresh");
  crl_case("crl-downgrade", "fresh", NULL);
  crl_case("crl-restart-old", "current", NULL);
  flip_word("crl.v2");
  crl_case("crl-damaged", "fresh", NULL);
  flip_word("crl.v2");
  char live[4200], pending[4200];
  snprintf(live, sizeof(live), "%s/crl.v2", checkpoint);
  snprintf(pending, sizeof(pending), "%s/crl.pending", checkpoint);
  char alias[4200];
  snprintf(alias, sizeof(alias), "%s/alias", keys);
  ASSERT(!link(live, alias));
  crl_case("crl-linked", "fresh", NULL);
  ASSERT(matches("private_record") == 1);
  ASSERT(!unlink(alias) && !chmod(live, 0640));
  crl_case("crl-permissions", "fresh", NULL);
  ASSERT(matches("private_record") == 1);
  ASSERT(!chmod(live, 0600));
  ASSERT(!link(live, pending));
  crl_case("crl-interrupted", "fresh", NULL);
  ASSERT(!unlink(pending));
  crl_case("crl-resume", "fresh", "fresh");
  crl_case("crl-restore", "fresh", "revoked");
  crl_case("crl-restore-rollback", "fresh", NULL);

  // A signed withdrawal of the coordinator must survive both restart
  // and in-flight recovery. Invalid higher numbers must not poison it.
  ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/local", keys) <
         (int)sizeof(checkpoint));
  ASSERT(!mkdir(checkpoint, 0700));
  crl_case("crl-local-seed", "fresh", "fresh");
  // The other job saved the same signed list offered on restart.
  // Its revision record must still fail under this job's identity.
  snprintf(alias, sizeof(alias), "%s/crl.v2", checkpoint);
  ASSERT(!renameat2(AT_FDCWD, live, AT_FDCWD, alias, RENAME_EXCHANGE));
  crl_case("crl-cross", "revoked", NULL);
  ASSERT(matches("memcmp(sum, stored") == 1);
  ASSERT(!renameat2(AT_FDCWD, live, AT_FDCWD, alias, RENAME_EXCHANGE));
  // A signed withdrawal on the startup-denial path must not advance
  // another job's revision. The following fresh restart also checks this.
  expected_job = "new";
  crl_case("crl-local-wrong-job", "local", NULL);
  ASSERT(matches("strcmp(expected, id)") == 1);
  expected_job = NULL;
  crl_case("crl-local-foreign", "foreign-local", NULL);
  crl_case("crl-local-expired", "expired-local", NULL);
  crl_case("crl-local-live", "fresh", "local");
  crl_case("crl-local-live-rollback", "fresh", NULL);
  ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/job", keys) <
         (int)sizeof(checkpoint));
  crl_case("crl-local-start", "local", NULL);
  crl_case("crl-local-start-rollback", "revoked", NULL);
  test_external_state();
}
