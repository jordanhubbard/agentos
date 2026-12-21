# Retiring a local reservation after supervisor death

The [warm handoff](standby.md) charges two boards for serial replacement
or three for an already booted spare. An abandoned reservation can block
the next placement. Releasing it on timeout could admit another writer
while the original QEMU process still has the disk open.

## Repeat the experiment

Use the [runbook](runbook.md) for the ARM Buildroot image, QEMU 10.2.1,
SDK and etcd prerequisites. Use Linux with visible child processes in
/proc, OFD locking on local scratch storage and a private checkout.
Allow up to three simultaneous 2 GiB boards plus the switch and store.
Run one scenario per checkout at a time. For example, run

```sh
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=writing AOS_SUPERVISOR_SLOTS=3
make qualification-checkpoint-warm-writes-spare
```

Repeat the first command for every row and both slot counts. The second
command is the control with the supervisor alive. Defaults are committed
and three slots. Keep the printed evidence directory private. Its worker
subdirectory holds the handoff trace and guest consoles. Inspect the
outer result.json and events.jsonl for the termination and audit verdict.

| Phase | Recorded owner suffix | Barrier | Boards alive with two / three slots |
|---|---|---|---|
| running | reserved-1 | Source writing, receivers paused | 2 / 3 |
| staged | staged-1 | Source reaped, cut persisted before disk population | 1 / 2 |
| committed | target-2 | Replacement committed before activation | 1 / 1 |
| writing | target-2 | Target acknowledged new synchronized records | 1 / 1 |
| exited | target-2 | Target exited and disk checked before release | 0 / 0 |

The private network switch adds one emulator in every case. The last
three cases include loss of the first prepared receiver.

## Authority and failure handling

1. The [outer Linux process](../../xtask/src/qualification/quorum/supervisor/linux.rs)
   owns the private three-member store and acts as child subreaper.
   The [supervisor](../../xtask/src/qualification/quorum/supervisor.rs)
   controls QMP, raw media, network forwarding and the handoff.
   It stops itself at a specified barrier. The parent checks the stopped
   status, enumerates children and matches each live board to its open
   disk by device and inode. It checks lock contention and records store
   revisions. A first reconciliation attempt must reject the live PID.
2. SIGKILL removes the supervisor. Parent-death signals kill its emulators.
   The subreaper requires SIGKILL status for every inventoried process.
   In the writing case it checks the acknowledged disk prefix under lock.
3. Each new reconciliation process gets a trusted private request. It
   rejects visible or duplicate PIDs, a reachable switch and replaced,
   aliased or locked media. It checks the source token and holds exclusive
   locks on the inventoried disks across the store operation. Tests
   substitute an occupied PID and a listening socket and retain a real
   conflicting disk lock. PID reuse itself is not forced.
4. After leader loss, pausing another member prevents a linearizable
   owner read. Resume that peer and require the old owner and revision.
   Stale owner and spare revisions must fail separately. A single etcd
   transaction compares the owner, reservation, applicable source cut and
   absence of the audit record. It deletes the owner and any spare charge
   and records the former owner suffix and revision under
   `audit/<instance>/supervisor-fenced`. Replay must fail. Read back both
   absent keys and the audit value before reporting success.

If custody or quorum is uncertain, leave capacity unavailable. A lost
write reply can hide a committed transaction. Recheck the audit and
current ownership on quorum before any further action. Never infer a
safe restart from an elapsed timeout or a missing process alone.

The host, outer process, credentials, emulator binaries, private files
and process namespace remain trusted. Advisory locks cannot stop a
malicious host. The helper accepts trusted input only. It has no remote
API or independent proof of the supplied inventory. Killing the parent,
a node outage, malicious controller, arbitrary crash between barriers
and recovery of service are outside this experiment. The store and media
are disposable. A successful retirement deliberately leaves zero writers.

## December 20 evidence and limitations

The [source manifest](dec20/supervisor-source.sha256) identifies the
qualification changes over 58cfa1fbcb used by all matrix workers. The
additional warm.rs change is test-only. Check with
`sha256sum -c docs/qualification/dec20/supervisor-source.sha256`.
The [trial records](dec20/supervisor-trials.jsonl) contain selected
outer events followed by worker events. Their order across processes
does not represent a common clock. Each receipt measures from the kill
attempt through reap, then through all remaining probes and readbacks.
The intentional minority timeout dominates the latter measurement.

Keep the failed pilots separate. Run suffix CAsFiB rejected the etcd
server's alternate timeout diagnostic. The probe now tests quorum with
a read before writing and accepts the two observed timeout forms.
Om2GYH and DXOjBA rejected a live-process diagnostic containing a PID.
The refusal text is now fixed and the inventory records PIDs separately.
In 0bu3rX the guest returned to its prompt without the combined disk and
ping success marker. The supervisor exited before the intended barrier.
The failing subcommand remains undetermined. A passing repeat cannot
establish absence of intermittent guest I/O faults.

The initial host regression failed at the disconnect assertion in
warm.rs. A concurrent fork can keep a socket reference alive briefly.
The test now explicitly shuts down the sender's write half before
checking EOF. The rerun of `make test-host` passed with optional
remoteos-sdl skipped. `cargo test -p xtask` passed 201 library and two
additional tests. No kernel, PD or guest source changed in this increment.

Control checkpoint-warm-writes-spare-LF5XCE completed in 77,893 ms
with 15 synchronized records on disk. Application receipt took 5,574 ms,
missing the 5,000 ms target. Service recovery after a supervisor crash
remains open under task_48e47453ce964f0f89567eb1e83f731c.
