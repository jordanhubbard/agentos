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
  int finish = !strncmp(name, "crl-sync-finish-", 16);
  int confirm = !strncmp(name, "crl-sync-confirm-", 17);
  int damage = !strcmp(name, "crl-sync-confirm-damage");
  int stall = !strcmp(name, "crl-sync-confirm-stall");
  int deny_finish = finish && strcmp(update, "current");
  int accept = acceptance_test();
  int between = !strncmp(name, "crl-between-", 12);
  int obstruct = !strcmp(name, "crl-policy-write") || !strcmp(name, "crl-between-write");
  char live[4200], pending[4200];
  unsigned char before[72];
  int publish = !strncmp(name, "crl-publish-", 12);
  int resume = !strcmp(name, "crl-resume") || !strcmp(name, "crl-state-resume");
  int restore = !strcmp(name, "crl-restore") || !strcmp(name, "crl-local-live");
  int sync = !strncmp(name, "crl-sync-", 9);
  int success = worker || finish || confirm || resume || !strcmp(name, "crl-publish-refresh") ||
                !strcmp(name, "crl-sync-valid") ||
                !strcmp(name, "crl-sync-volatile") ||
                !strcmp(name, "crl-sync-state-restart") ||
                !strcmp(name, "crl-sync-state-recovered") ||
                !strcmp(name, "crl-sync-fleet-seed") ||
                !strcmp(name, "crl-sync-fleet-restart") ||
                !strcmp(name, "crl-refresh") ||
                !strcmp(name, "crl-local-seed") || !strcmp(name, "crl-state-seed");
  unsigned slots[6];
  const char *fault = worker ? "paused-expiry" : finish ? "pause-finish" : NULL;
  if (damage || stall)
    fault = damage ? "damage-finish" : "stall-finish";
  slots[0] = launch("0", "worker-0", "0", fault, shader);
  int mixed = !strcmp(name, "crl-mixed") || !strcmp(name, "crl-sync-mixed") ||
              !strcmp(name, "crl-sync-confirm-mixed");
  if (mixed || !strcmp(name, "crl-admission")) {
    expect(slots[0], 2);
    wait_for(mixed ? "reject profile" : "reject revocation");
    ASSERT(!matches("joined ") && !matches("\"map\":"));
    cleanup();
    goto passed;
  }
  wait_for("joined 0 after map 0");
  if (!worker && !finish && !accept && !restore && !publish && !between)
    install_list(update);
  for (unsigned i = 1; i < 6; ++i) {
    char id[] = "worker-0";
    id[7] += i;
    slots[i] = launch(id + 7, id, id + 7, damage ? fault : NULL, shader);
  }
  if (worker || finish || accept || restore || publish || between) {
    pid_t pid = pids[worker || finish ? slots[0] : server];
    int status;
    ASSERT(waitpid(pid, &status, WUNTRACED) == pid && WIFSTOPPED(status));
    if (finish)
      ASSERT(occurrences("0", "paused before finish after map 9") == 1 &&
             matches("\"verified\":true") == 9);
    if (publish) {
      unsigned prior = strcmp(name, "crl-publish-cpu") != 0;
      ASSERT(matches(prior ? "paused before map publication 2 tiles 6"
                           : "paused before map publication 1 tiles 6") == 1);
      ASSERT(matches("\"map\":") == prior && matches("\"verified\":true") == prior);
    }
    if (between)
      ASSERT(matches("paused after releasing slot zero") == 1 &&
             matches("\"verified\":true") == 9);
    if (obstruct) {
      snprintf(live, sizeof(live), "%s/crl.v2", checkpoint);
      snprintf(pending, sizeof(pending), "%s/crl.pending", checkpoint);
      FILE *floor = fopen(live, "rb");
      ASSERT(floor && fread(before, 1, sizeof(before), floor) == sizeof(before) &&
             fgetc(floor) == EOF && feof(floor) && !fclose(floor));
      ASSERT(!mkdir(pending, 0700));
    }
    install_list(update);
    ASSERT(!kill(pid, SIGCONT));
  }
  struct timespec started = {0};
  if (stall) {
    int status;
    pid_t pid = pids[slots[0]];
    ASSERT(waitpid(pid, &status, WUNTRACED) == pid && WIFSTOPPED(status));
    ASSERT(occurrences("0", "paused after partial finish receipt") == 1);
    ASSERT(!clock_gettime(CLOCK_MONOTONIC, &started));
  }
  expect(server, damage || stall ? 3 : success ? 0 : 2);
  if (between) {
    ASSERT(!matches("\"maps\":") && matches("\"map\":") == 9);
    expect(slots[0], 0);
    for (unsigned i = 1; i < 6; ++i)
      expect(slots[i], 2);
    if (!obstruct) {
      ASSERT(matches("revocation policy denied before send") == 1);
      goto passed;
    }
  }
  if (obstruct) {
    ASSERT(matches("checkpoint rejected policy write errno 17") == 1);
    if (!between) {
      ASSERT(!matches("\"map\":") && !matches("\"verified\":"));
      for (unsigned i = 0; i < 6; ++i)
        expect(slots[i], 2);
    }
    unsigned char after[sizeof(before)];
    FILE *floor = fopen(live, "rb");
    ASSERT(floor && fread(after, 1, sizeof(after), floor) == sizeof(after) &&
           fgetc(floor) == EOF && feof(floor) && !fclose(floor) &&
           !memcmp(before, after, sizeof(before)) && !rmdir(pending));
    goto passed;
  }
  if (confirm) {
    const char *report = damage ? "\"finish_confirmed\":0,\"finish_unconfirmed\":63}"
                         : stall ? "\"finish_confirmed\":62,\"finish_unconfirmed\":1}"
                                 : "\"finish_confirmed\":63,\"finish_unconfirmed\":0}";
    ASSERT(matches(report) == 1 && matches("\"maps\":9,\"status\":0") == 1);
    if (stall) {
      struct timespec end;
      ASSERT(!clock_gettime(CLOCK_MONOTONIC, &end));
      long ms = (end.tv_sec - started.tv_sec) * 1000 +
                (end.tv_nsec - started.tv_nsec) / 1000000;
      printf("partial receipt wait %ld ms\n", ms);
      ASSERT(ms >= 25000 && ms < 40000);
      ASSERT(!kill(pids[slots[0]], SIGKILL));
    }
  }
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
      expect(slots[i], stall && !i ? 137 : (worker || deny_finish) && !i ? 2 : 0);
    if (finish) {
      ASSERT(occurrences("0", "revocation policy denied before finish") ==
             (unsigned)deny_finish);
      ASSERT(occurrences("0", "accepted finish after map 9") ==
             (unsigned)!deny_finish);
    }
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
    } else if (!strcmp(name, "crl-sync-tail")) {
      expect(slots[0], 2);
      ASSERT(occurrences("0", "rejected policy trailing data") == 1);
      ASSERT(!occurrences("0", "CM5_POLICY applied"));
    } else if (strncmp(name, "crl-sync-ack-", 13))
      ASSERT(occurrences("0", "policy rejected slot 0 map 1") == 1);
    if (!strcmp(name, "crl-sync-send-revoked"))
      ASSERT(occurrences("0", "local 17 received 21") == 1);
    cleanup();
  } else if (publish) {
    unsigned prior = strcmp(name, "crl-publish-cpu") != 0;
    ASSERT(matches("\"map\":") == prior && matches("\"verified\":true") == prior);
    ASSERT(matches("revocation policy denied before publication") == 1);
    ASSERT(matches("pending map output untouched") == 1);
    if (!strcmp(name, "crl-publish-cached"))
      ASSERT(matches("\"restored\":6,\"pending\":0") == 2);
    if (!strcmp(name, "crl-publish-partial"))
      ASSERT(matches("\"resume\":2,\"restored\":5,\"pending\":1") == 1);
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

static unsigned claim_coordinator(const char *label) {
  char file[100];
  snprintf(file, sizeof(file), "%s-%s.log", scenario, label);
  ASSERT(!unlink(file) || errno == ENOENT);
  unsigned server = launch(label, "coordinator", NULL, NULL, shader);
  wait_label(label, "\"port\":");
  FILE *f = fopen(file, "r");
  ASSERT(f && fscanf(f, "{\"port\":%5[0-9]", port) == 1 && !fclose(f));
  return server;
}

static void test_worker_claim(void) {
  const char *saved = bin;
  bin = "./pool-net";
  scenario = "crl-sync-state-claim";
  install_list("current");
  ASSERT(!close(state_enroll("owner")));
  unsigned first = claim_coordinator("first");
  unsigned owner = launch("owner", "worker-0", "0", NULL, shader);
  wait_label("first", "joined 0 after map 0");
  int status;
  ASSERT(!kill(pids[owner], SIGSTOP) &&
         waitpid(pids[owner], &status, WUNTRACED) == pids[owner] &&
         WIFSTOPPED(status));

  // Same leaf and signed state on independent inodes, another TLS listener.
  ASSERT(!close(state_enroll("copy")));
  unsigned second = claim_coordinator("root");
  unsigned duplicate = launch("copy", "worker-0", "0", NULL, shader);
  const char *denied = "worker identity already active";
  for (int i = 0; i < 500 && !matches("joined ") &&
                  !occurrences("copy", denied); ++i)
    usleep(10000);
  ASSERT(!matches("joined ") && !occurrences("copy", "CM5_STATE restored") &&
         occurrences("copy", denied) == 1);
  expect(duplicate, 2);
  ASSERT(!kill(pids[owner], SIGKILL) && !kill(pids[first], SIGKILL));
  expect(owner, 137);
  expect(first, 137);

  // A crash must release the claim. Restart from the authoritative directory.
  ASSERT(snprintf(worker_state, sizeof(worker_state), "%s/owner", keys) <
         (int)sizeof(worker_state));
  unsigned slots[6];
  for (unsigned i = 0; i < 6; ++i) {
    char id[] = "worker-0";
    id[7] += i;
    slots[i] = launch(id + 7, id, id + 7, NULL, shader);
  }
  expect(second, 0);
  for (unsigned i = 0; i < 6; ++i)
    expect(slots[i], 0);
  ASSERT(matches("joined ") == 6 && matches("\"verified\":true") == 9 &&
         occurrences("0", "CM5_POLICY applied ") == 9);
  children = 0;
  bin = saved;
  printf("{\"scenario\":\"%s\",\"passed\":true}\n", scenario);
}

static void test_worker_state(void) {
  test_worker_claim();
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

static void test_external_state(void) {
  char state[4096], id[65];
  ASSERT(snprintf(state, sizeof(state), "%s/coordinator-state", keys) < (int)sizeof(state));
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

static void test_confirm(void) {
  crl_case("crl-sync-confirm-mixed", "current", "");
  job_path("confirm");
  ASSERT(!mkdir(checkpoint, 0700));
  crl_case("crl-sync-confirm-valid", "current", "current");
  crl_case("crl-sync-downgrade", "current", NULL);
  crl_case("crl-sync-confirm-resume", "current", "current");
  ASSERT(matches("\"pending\":0") == 9);
  checkpoint[0] = 0;
  crl_case("crl-sync-confirm-damage", "current", "current");
  crl_case("crl-sync-confirm-stall", "current", "current");
}

static void test_revocation(void) {
  job_path("between-write");
  ASSERT(!mkdir(checkpoint, 0700));
  crl_case("crl-between-write", "current", "fresh");
  job_path("between-revoke");
  ASSERT(!mkdir(checkpoint, 0700));
  crl_case("crl-between-revoke", "current", "local");
  checkpoint[0] = 0;
  crl_case("crl-sync-finish-valid", "current", "current");
  crl_case("crl-sync-finish-revoked", "current", "local");
  crl_case("crl-sync-finish-missing", "current", "missing");
  job_path("policy-write");
  ASSERT(!mkdir(checkpoint, 0700));
  crl_case("crl-policy-write", "current", "fresh");
  checkpoint[0] = 0;
  crl_case("crl-publish-cpu", "current", "revoked");
  crl_case("crl-publish-compute", "current", "revoked");
  job_path("publication");
  ASSERT(!mkdir(checkpoint, 0700));
  crl_case("crl-publish-refresh", "current", "fresh");
  ASSERT(copy_job("partial-publication") > 0);
  char tile[4200];
  ASSERT(snprintf(tile, sizeof(tile), "%s/map-2-offset-4.tile", checkpoint) <
         (int)sizeof(tile));
  ASSERT(!unlink(tile));
  crl_case("crl-publish-partial", "fresh", "revoked");
  job_path("publication");
  crl_case("crl-publish-cached", "fresh", "revoked");
  crl_case("crl-publish-rollback", "fresh", NULL);
  ASSERT(matches("current->number >= saved.number") == 1);
  checkpoint[0] = 0;
  crl_case("crl-sync-valid", "current", "fresh");
  crl_case("crl-sync-volatile", "current", "current");
  test_worker_state();
  crl_case("crl-sync-conflict", "conflict", "conflict");
  crl_case("crl-sync-old", "old", "old");
  crl_case("crl-sync-corrupt", "current", "fresh");
  crl_case("crl-sync-tail", "current", "fresh");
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
