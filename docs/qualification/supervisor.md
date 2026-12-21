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
| claimed | target-2 | Claimant killed after its permit write, receiver paused | 1 / 1 |
| retired | target-2 | Activation slot retired, receiver paused | 1 / 1 |
| writing | target-2 | Target acknowledged new synchronized records | 1 / 1 |
| exited | target-2 | Target exited and disk checked before release | 0 / 0 |

The private network switch adds one emulator in every case. The last
five cases include loss of the first prepared receiver.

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

The [source manifest](dec20/supervisor-source.sha256) at b0112da257 identifies the
qualification changes over 58cfa1fbcb used by all matrix workers. The
additional warm.rs change is test-only. Check with
`sha256sum -c docs/qualification/dec20/supervisor-source.sha256` at that commit.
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
missing the 5,000 ms target. See the separate cold restart trial
under task_48e47453ce964f0f89567eb1e83f731c.

## Cold restart after supervisor loss

Run the following in the same lab, one command at a time.

```sh
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=recovering AOS_SUPERVISOR_SLOTS=2
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=recovering AOS_SUPERVISOR_SLOTS=3
make qualification-checkpoint-warm-writes-recovery
```

The first two variants use the writing barrier. The final command
exercises the earlier [guest loss case](writer.md) with the supervisor
alive. Before building the receiver the supervisor saves the original
loader and image and records their digests. The outer process retains
the private directory after supervisor loss.

For recovering, the transaction at the cleanup probe changes target-2 to
fenced-2 and records the destination disk digest while holding the disk
lock. It retains the admission and any spare charge. The outer process
checks this state on quorum, takes custody again, checks the saved boot
files and reconstructs every destination byte from the instance and
validated record sequence. Its independent expectation includes zeroes
outside the authorized ranges. A mismatch prevents any boot.

The existing cold boot path copies the disk to new storage, checks the
copy, rejects admission with the original stale digest and requires the
fenced digest for epoch 3. Replay and old-owner release must fail. The
outer process now directly controls a fresh switch and board. Guest
checks cover absent temporary files, the last record, saved page digest,
both disk tokens, a new synced write and ICMP. The timer starts at the
supervisor kill attempt and stops at the guest success marker. It
includes minority and stale-request probes. The test then shuts down
the new board, checks the whole changed disk and both originals and
releases the charge. The outer process reads back key absence and audit.

RAM, shell state and connections are lost. The response measures a
fresh diagnostic workload, with no automatic resumption of the old
application. These tests assume the Linux custodian and local media
survived. If it fails during restart, leave ownership reserved pending
independent fencing. No remote power or storage authority is exercised.

### Missing fence reply

In the three-slot recovering case a second SIGKILL terminates the
reconciler after etcd reports success but before the custodian receives
a decision. The parent checks the signal, diagnostic and empty reply.
It requires a denied retry, a matching linearizable fence audit, the
fenced owner and the original spare revision. The recovery admission
transaction still has to match the digest in the store. The two-slot
case receives the reply normally. This tests loss of the reconciler
reply with a surviving quorum. A timed-out transaction during loss of
quorum still requires independent readback before any restart.

The [restart trial records](dec20/restart-trials.jsonl) identify the
[initial implementation](dec20/restart-source.sha256) as `restart` and
the [additional reply failure](dec20/reply-source.sha256) as `reply`.
Both use b0112da257 as their base. Events from the custodian come first,
then the supervisor's events. The two streams have independent clocks.
The shared receipt timer measures the interval across both deaths.

The [custodian replacement lab](custody.md) extends this experiment to
three stops at which the custodian has published a complete inventory.
Leave AOS_CUSTODY_LOSS unset to reproduce the earlier scenarios.

## Reimport after the supervisor dies with a sealed guest

Run this additional three-slot case with the same prerequisites and a
short private scratch path. Allow extra space for several copies of
512 MiB of guest RAM and a 64 MiB raw volume.

```sh
unset AOS_CUSTODY_LOSS AOS_RECEIVER_PERIOD AOS_RECEIVER_IPC AOS_KEEP_CHECKPOINT AOS_FP_RELOAD
export TMPDIR=/var/tmp
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=sealed AOS_SUPERVISOR_SLOTS=3 AOS_CHECKPOINT_FAULTS=1
```

The [ABI 7 source](receiver.md) runs the Linux EL0 FP probe and the
writer. The supervisor stops after source exit and publication of the
sealed guest in private scratch. The custodian records the manifest
digest against the worker event before SIGKILL. Two paused receivers
and the private switch die with the supervisor. Both original standby
disks must pass the custody checks. The custodian and worker share
a trusted host account. The local event log supplies a consistency
check and has no independent authentication.

```text
staged-1   + source fence + both standby disks fenced
    |  compare owner and slot revisions, cut and audit history
    v
inspecting-1   (no writer, slot 3 held)
    |  sealed files -> private staging -> fresh stopped receiver
    |  require matching instance, manifest, hashes and readback cut
    |  compare inspection epoch, source fence and spare reservation
    v
retired   (owner and slot removed, inspection digest in audit)
```

The inspection state has no transition to an executing target. The
receiver build disables execution. Stale and replayed release requests
must fail. The optional fault sweep damages private copies of each
component and checks refusal before the clean import. To reproduce
the separate negative run, use a fresh disposable lab without the
sweep. During the minority probe after the outer reap event, change
the first four bytes of the scratch file `sealed/fp.bin` under the
directory in that run's `worker/paused.json`. Expect a failed result
with `bad checkpoint component fp.bin`, no outer target launch and
no inspection retirement. Check cleanup even on a failed result.

On error, treat ownership as unresolved. Preserve the private logs
and inspect the fence and process inventory. Never use a manifest
digest to authorize writes. This disposable lab tears down the store
and scratch even on failure. It cannot recover after host loss or loss
of the outer custodian. Application connections die with the switch.
The kill-to-release interval includes fault injection and a receiver
build and does not measure guest pause or service restoration.

## Recover a running guest after losing the supervisor

Use the Linux setup above and a private checkout. Leave the three-slot
reservation charged while replacing the two dead standbys with one
fresh board. Use the default ARM receiver profile. Run separately.

```sh
export TMPDIR=/var/tmp
unset AOS_CUSTODY_LOSS AOS_RECEIVER_PERIOD AOS_RECEIVER_IPC AOS_KEEP_CHECKPOINT AOS_FP_RELOAD AOS_RESTORE_LOSS
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=restore AOS_SUPERVISOR_SLOTS=3
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=restore AOS_RESTORE_LOSS=commit
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=restore AOS_RESTORE_LOSS=dispatch
```

Only the first command should succeed. For the last two require a
failed guardian result with SIGKILL, scratch removed, zero remaining
children and the expected `replacement_loss` in the outer event log.
A commit fault must precede network attachment and dispatch. A dispatch
fault must follow both. Reject a successful release after either kill.

The [custodian](../../xtask/src/qualification/quorum/supervisor/linux.rs)
uses the sealed trial's custody checks. It requests a different
transition for recovery.

```text
staged-1 + sealed ABI 7 + dead supervisor, boards and switch
  -> reloading-1 + supervisor fence audit + reload audit
     reconciler killed before reply, replay denied
     custodian reads back all three revisions and slot reservation
     import into a fresh standby with disconnected NIC and private disk
  -> target-2 + target audit + leased placement cooldown
     connect new private switch, dispatch, verify guest and new request
     reap receiver, reconstruct entire expected disk, check frozen source
  -> release owner and spare slot
```

The [commit transaction](../../xtask/src/qualification/quorum.rs)
requires the readback cut, admission revision on all three keys,
unchanged slot revision, and unused target audit. Exercise stale owner,
stale slot, wrong digest and replay. Only the cooldown expires. The
[importer](../../xtask/src/qualification/handoff/checkpoint/import.rs)
uses the original lab execution image and independent pinned component
copies. The surviving custodian needs the original private worker
evidence for the shell, writer and FP witnesses. This assumes trusted
host processes, local scratch and exclusive control of the build tree.
The stopped inspection scenario cannot request this transition.

Measure dispatch and successful HTTP verification from the supervisor
kill. This includes deliberate refusal trials, majority disruption,
standby boot and guest checks. The guest initiates a distinct request
for a different payload after the old switch dies. The original stream
is lost. Guest uptime and record timestamps measure guest progress.
They cannot measure the host outage. Neither fault against the outer
custodian establishes persistence through host loss. The guardian
destroys the local quorum with this disposable lab. Never infer a
valid rollback or grant another writer from missing lab state.

For a separate image mismatch test, use a disposable checkout of
the restore case. After `kill_to_reap_ms` and before the minority
probe completes, move the private checkout's generated
`_build/qemu_virt_aarch64/agentos.img` aside and replace it with a
regular file containing the ASCII bytes `image mismatch`. Require
`sealed execution image changed` before any outer receiver launch,
commit or dispatch. Restore the generated image after cleanup.

To check the two crash receipts, set `F` to that run's printed
evidence directory and `POINT` to `commit` or `dispatch`.

```sh
jq -e '.passed == false and .cleanup.scratch_removed and
  .cleanup.children_remaining == 0 and
  (.cleanup.worker_status | contains("SIGKILL"))' "$F/result.json"
jq -es --arg point "$POINT" '
  map(.event) | ($point == "dispatch") as $sent |
  (.[-1].replacement_loss == $point) and
  any(.[]; .phase == "commit") and
  (any(.[]; .phase == "standby-linked") == $sent) and
  (any(.[]; .phase == "dispatched") == $sent) and
  all(.[]; .released != true) and
  ([.[] | select(.from=="reloading-1" and .to=="target-2") | .result]
    == ["FAILURE","FAILURE","FAILURE","SUCCESS","FAILURE"])
' "$F/events.jsonl"
```

## Cold recovery after a second controller dies

To retain the cold guest's verified disk and boot files, use the
[volume procedure](volume.md) before launching this case. Without
`AOS_VOLUME_ROOT` the guardian removes all guest data on teardown.

Use the Linux restore setup above. Use separate disposable checkouts
or run sequentially. Leave `AOS_RESTORE_LOSS` and `AOS_CUSTODY_LOSS`
unset. The three board slots stay reserved through recovery.

```sh
export TMPDIR=/var/tmp
unset AOS_RESTORE_LOSS AOS_CUSTODY_LOSS AOS_RECEIVER_PERIOD AOS_RECEIVER_IPC AOS_KEEP_CHECKPOINT AOS_FP_RELOAD
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=restore AOS_RESTORE_TAKEOVER=commit
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=restore AOS_RESTORE_TAKEOVER=writing
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=restore AOS_RESTORE_TAKEOVER=damage
```

The [second controller](../../xtask/src/qualification/quorum/supervisor/linux/replacement.rs)
inherits a pinned sealed input and the reloading reservation over an
anonymous file. The lab parent retains the three-member mTLS store
with two live voters, ownership of private scratch and Linux subreaper
custody. The controller owns the new QMP sockets and private switch.
The initial supervisor and replacement have separate event clocks in
`worker/` and `replacement/`. Correlate by instance and cut. Use the
parent's elapsed intervals for the two process losses.

|Mode|Controller kill point|Required result|
|---|---|---|
|commit|After target ownership, before NIC attachment|Cold guest reads the exact source record prefix and an empty target marker.|
|writing|After a new HTTP transfer and at least two additional synced records|Cold guest reads the newest complete disk, including any complete record after the last acknowledgement.|
|damage|Same as writing, then one byte at 4 MiB is flipped on the exclusively locked private disk|Failed scenario with `unexpected recovered sector`, no epoch three or cold boot.|

The parent matches the stopped controller's children to the open disk
inode and switch. The VM can still write until reaped. The parent
requires SIGKILL exit for all three processes, disconnected switch,
unchanged source disk hash and exclusive file locks. It independently
reconstructs every byte of the 64 MiB target. Unexplained writes,
including a torn tail, prevent admission. The negative case leaves
the record log intact.

```text
source-1 -> staged-1 -> reloading-1 -> target-2
                                           |
                        replacement killed and children reaped
                        verify exact disk and wait for majority
                                           |
                     volume fence + recovered-3 + audit (one txn)
                                           |
                     cold boot on copy -> read -> write -> exit
                                           |
                     check full disk delta -> release slot and owner
```

The recovery transaction checks the source fence, supervisor and
reload audit revisions, slot identity and revision, target owner and
its original target audit. It rejects stale revisions and replay. An
obsolete target release must also fail. The cold guest uses saved
source boot files and a private copy of the verified disk. Require
absence of previous volatile markers, readback of the last record,
a synchronized marker at 3 MiB, ping and a new `/cold-<instance>`
HTTP response with matching digest. The guest and TCP session are
new. Loss-to-service includes a deliberate minority timeout. Never
resume the sealed guest after acknowledging newer target writes.

The local account, lab parent, QEMU, store and private directories
remain trusted. The lab assumes cooperative controllers and exclusive
local custody. Losing the parent, losing the machine or accessing a
shared volume from another machine requires independent fencing.
No physical recovery or durable distributed storage claim follows.

Set `F` to the printed evidence directory. For either positive case
check the custodian's readback and release sequence as follows.

```sh
jq -e '.passed and .cleanup.scratch_removed and .cleanup.children_remaining==0 and
  (.evidence.recovery | .cold.epoch==3 and .cold.running_writers==0 and
   .volatile_state_preserved==false and .connection_preserved==false and
   (if .second_loss=="writing" then
      .records.target >= .records.acknowledged and
      .records.acknowledged >= (.records.source+2) and .cold.durable_disk!=.cold.cut_disk
    else .second_loss=="committed" and .cold.durable_disk==.cold.cut_disk end))' "$F/result.json"
jq -es 'map(.event) |
  any(.[]; .replacement_reaped and .live_denied and .conflict_denied) and
  any(.[]; .minority_read_refused=="replacement-minority") and
  ([.[] | select(.from=="target-2" and .to=="recovered-3") | .result] ==
    ["FAILURE","FAILURE","SUCCESS","FAILURE"]) and
  ([.[] | select(.phase | IN("cold-readback","cold-http","cold-released")) | .phase] ==
    ["cold-readback","cold-http","cold-released"])' "$F/events.jsonl"
```

For the deliberately damaged case require the failed receipt instead.

```sh
jq -e '.passed==false and .error=="unexpected recovered sector" and
  .cleanup.children_remaining==0 and .cleanup.scratch_removed' "$F/result.json"
jq -es 'any(.[]; .event.replacement_damage==4194304) and
  all(.[]; .event.to!="recovered-3")' "$F/events.jsonl"
test ! -e "$F/cold"
```

## Consumed activation slots

Use the Linux lab setup above. Run the following in a prepared private
checkout. For independent runs, change the phase and slot count on
the same Make target.

```sh
export TMPDIR=/var/tmp
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
for phase in claimed retired; do
  for slots in 2 3; do
    timeout -k 15 405 make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE="$phase" AOS_SUPERVISOR_SLOTS="$slots" || exit 1
  done
done
```

The worker uses the [existing decision protocol](controller.md#revision-bound-claims)
before guest activation. In claimed it kills the decision process after
the successful claim write. In retired it consumes a vacant slot.
After a duplicate refusal the worker stops. The outer custodian reads
the activation from etcd and observes the processes and disks. Killing
the stopped supervisor destroys its live runtime state.

The fresh reconciler checks local custody and conditionally releases
the reservation. Its transaction compares the exact cut and activation
suffix, the single activation version and modification revision, and
the promotion audit at the owner revision. It writes the activation
audit and supervisor audit together. The ordinary committed path
requires an unused activation slot. A consumed record must survive.
Three-slot trials kill the reconciler before it can reply. The custodian
requires replay refusal, matching audit revisions, an unchanged durable
activation and absent owner and slot. It grants no new execution.

If reconciliation is inconclusive, retain the disks and store evidence,
keep the guest offline and investigate outside the failed process.
Never delete an activation record to make a retry succeed. A new guest
launch needs an independent recovery decision and proof of fencing.
See the [test ledger](dec21/supervisor-claims/README.md).
