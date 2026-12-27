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
  int resume = !strcmp(name, "crl-resume");
  int restore = !strcmp(name, "crl-restore") || !strcmp(name, "crl-local-live");
  int sync = !strncmp(name, "crl-sync-", 9);
  int success = worker || resume || !strcmp(name, "crl-sync-valid") ||
                !strcmp(name, "crl-sync-volatile") ||
                !strcmp(name, "crl-sync-state-restart") ||
                !strcmp(name, "crl-sync-state-recovered") ||
                !strcmp(name, "crl-sync-fleet-seed") ||
                !strcmp(name, "crl-sync-fleet-restart") ||
                !strcmp(name, "crl-refresh") ||
                !strcmp(name, "crl-local-seed");
  unsigned slots[6];
  slots[0] =
      launch("0", "worker-0", "0", worker ? "paused-expiry" : NULL, shader);
  int mixed = !strcmp(name, "crl-mixed") || !strcmp(name, "crl-sync-mixed");
  if (mixed || !strcmp(name, "crl-admission")) {
    expect(slots[0], 2);
    wait_for(mixed ? "reject profile" : "reject revocation");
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
  if (!strncmp(name, "crl-sync-fleet-", 15)) {
    const char *expected = !strcmp(name, "crl-sync-fleet-seed")
                               ? "CM5_STATE restored local 17 received 17"
                               : "CM5_STATE restored local 17 received 18";
    for (unsigned i = 0; i < 6; ++i) {
      char label[] = "0";
      label[0] += i;
      ASSERT(occurrences(label, expected) == 1);
    }
  }
  if (success) {
    if (sync) {
      ASSERT(matches("CM5_POLICY ready ") == 9);
      for (unsigned i = 0; i < 6; ++i) {
        char label[] = "0";
        label[0] += i;
        ASSERT(occurrences(label, "CM5_POLICY applied ") == 9);
      }
    }
    if (resume)
      ASSERT(matches("\"pending\":0") == 9);
    for (unsigned i = 0; i < 6; ++i)
      expect(slots[i], worker && !i ? 2 : 0);
    ASSERT(matches("\"verified\":true") == 9 &&
           matches("\"retries\":1,") == (unsigned)worker);
    if (worker)
      ASSERT(occurrences("0", "revocation policy denied before execution"));
  } else if (sync) {
    ASSERT(matches("policy acknowledgement failed slot 0 map 1") == 1);
    ASSERT(!matches("CM5_POLICY ready") && !matches("\"map\":"));
    if (!strcmp(name, "crl-sync-state-stage") ||
        !strcmp(name, "crl-sync-state-commit"))
      expect(slots[0], 137);
    else if (!strcmp(name, "crl-sync-state-short")) {
      expect(slots[0], 2);
      ASSERT(occurrences("0", "worker policy staging failed") == 1);
    } else if (strncmp(name, "crl-sync-ack-", 13))
      ASSERT(occurrences("0", "policy rejected slot 0 map 1") == 1);
    if (!strcmp(name, "crl-sync-send-revoked"))
      ASSERT(occurrences("0", "local 17 received 21") == 1);
    cleanup();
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

static void state_denied(const char *name, const char *message) {
  scenario = name;
  unsigned slot = launch("0", "worker-0", "0", NULL, shader);
  expect(slot, 2);
  ASSERT(occurrences("0", message) == 1 && !occurrences("0", "CM5_POLICY"));
  children = 0;
  printf("{\"scenario\":\"%s\",\"passed\":true}\n", name);
}

static void state_file(int dir, const char *name, const char *source) {
  char path[4096];
  ASSERT(snprintf(path, sizeof(path), "%s/%s.der", keys, source) <
         (int)sizeof(path));
  int in = open(path, O_RDONLY);
  int out = openat(dir, name, O_CREAT | O_TRUNC | O_WRONLY | O_NOFOLLOW, 0600);
  unsigned char data[65536];
  ASSERT(in >= 0 && out >= 0);
  ssize_t n = read(in, data, sizeof(data));
  ASSERT(n > 0 && write(out, data, n) == n && !fsync(out));
  ASSERT(!close(in) && !close(out) && !fsync(dir));
}

static int state_enroll(const char *name) {
  ASSERT(snprintf(worker_state, sizeof(worker_state), "%s/%s", keys, name) <
         (int)sizeof(worker_state));
  ASSERT(!mkdir(worker_state, 0700));
  int dir = open(worker_state, O_DIRECTORY | O_RDONLY | O_CLOEXEC);
  ASSERT(dir >= 0);
  state_file(dir, "local.der", "current");
  state_file(dir, "received.der", "current");
  return dir;
}

static void test_worker_state(void) {
  const char *denied = "worker policy state rejected before startup";
  for (unsigned i = 0; i < 6; ++i) {
    char name[] = "fleet-0";
    name[6] += i;
    ASSERT(!close(state_enroll(name)));
  }
  crl_case("crl-sync-fleet-seed", "current", "fresh");
  crl_case("crl-sync-fleet-rollback", "current", "current");
  crl_case("crl-sync-fleet-restart", "fresh", "fresh");

  int dir = state_enroll("pressure");
  crl_case("crl-sync-state-short", "current", "fresh");
  struct stat st;
  ASSERT(!fstatat(dir, "policy.pending", &st, AT_SYMLINK_NOFOLLOW) &&
         st.st_size == 96);
  state_denied("crl-sync-state-pressure", denied);
  ASSERT(!close(dir));
  dir = state_enroll("state");
  ASSERT(!unlinkat(dir, "received.der", 0));
  state_denied("crl-sync-state-missing", denied);
  ASSERT(!symlinkat("../current.der", dir, "received.der"));
  state_denied("crl-sync-state-link", denied);
  ASSERT(!unlinkat(dir, "received.der", 0));
  state_file(dir, "received.der", "trailing");
  state_denied("crl-sync-state-corrupt", denied);
  state_file(dir, "received.der", "current");
  ASSERT(!fchmod(dir, 0755));
  state_denied("crl-sync-state-access", denied);
  ASSERT(!fchmod(dir, 0700));
  ASSERT(!flock(dir, LOCK_EX));
  state_denied("crl-sync-state-locked", denied);
  ASSERT(!flock(dir, LOCK_UN));
  crl_case("crl-sync-state-stage", "current", "fresh");
  state_denied("crl-sync-state-pending", denied);
  // This is a disposable lab. Recover with the known signed source.
  state_file(dir, "received.der", "fresh");
  ASSERT(!unlinkat(dir, "policy.pending", 0) && !fsync(dir));
  crl_case("crl-sync-state-recovered", "fresh", "fresh");
  // Use a separate enrollment for the post-rename crash.
  ASSERT(!close(dir));
  dir = state_enroll("second");
  crl_case("crl-sync-state-commit", "current", "fresh");
  crl_case("crl-sync-state-rollback", "current", "current");
  crl_case("crl-sync-state-conflict", "other18", "other18");
  crl_case("crl-sync-state-restart", "fresh", "fresh");
  crl_case("crl-sync-state-withdraw", "fresh", "fresh");
  state_denied("crl-sync-state-withdrawn", denied);
  ASSERT(!close(dir));
  dir = state_enroll("third");
  state_denied("crl-sync-state-local", "revocation policy denied before startup");
  state_denied("crl-sync-state-local-rollback", denied);
  ASSERT(!close(dir));
}

static void test_revocation(void) {
  crl_case("crl-sync-valid", "current", "fresh");
  crl_case("crl-sync-volatile", "current", "current");
  test_worker_state();
  crl_case("crl-sync-conflict", "conflict", "conflict");
  crl_case("crl-sync-old", "old", "old");
  crl_case("crl-sync-corrupt", "current", "fresh");
  crl_case("crl-sync-send-revoked", "current", "fresh");
  crl_case("crl-sync-send-expired", "current", "fresh");
  crl_case("crl-sync-send-foreign", "current", "fresh");
  crl_case("crl-sync-send-trailing", "current", "fresh");
  crl_case("crl-sync-ack-digest", "current", "fresh");
  crl_case("crl-sync-ack-map", "current", "fresh");
  crl_case("crl-sync-ack-slot", "current", "fresh");
  crl_case("crl-sync-ack-missing", "current", "fresh");
  crl_case("crl-sync-mixed", "current", "");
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
  crl_case("crl-local-foreign", "foreign-local", NULL);
  crl_case("crl-local-expired", "expired-local", NULL);
  crl_case("crl-local-live", "fresh", "local");
  crl_case("crl-local-live-rollback", "fresh", NULL);
  ASSERT(snprintf(checkpoint, sizeof(checkpoint), "%s/job", keys) <
         (int)sizeof(checkpoint));
  crl_case("crl-local-start", "local", NULL);
  crl_case("crl-local-start-rollback", "revoked", NULL);
}
