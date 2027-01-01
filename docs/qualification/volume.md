# Retain an ARM recovery disk through lab teardown

For a mirrored live transfer, see [quarantine after an interrupted write](dec26/replica-intent/README.md) before reusing any export.

This Linux qualification scenario extends [second controller recovery](supervisor.md#cold-recovery-after-a-second-controller-dies).
Use the [ARM Buildroot and etcd prerequisites](runbook.md) in a private
checkout. Use a local filesystem supporting directory locks, fsync and
renameat2 with RENAME_NOREPLACE. Each generation holds a 64 MiB raw disk
and the exact source loader and system image. Allow room for two more
copies in temporary storage during import. Keep the volume root outside
the guardian's scratch tree. The unencrypted files include bootable code
and guest data. Keep them private and out of Git.

## Produce generation one

```sh
export TMPDIR=/var/tmp
unset AOS_CUSTODY_LOSS AOS_RESTORE_LOSS AOS_VOLUME_FAULT AOS_VOLUME_PIN
unset AOS_RECEIVER_PERIOD AOS_RECEIVER_IPC AOS_KEEP_CHECKPOINT AOS_FP_RELOAD
mkdir -p "$HOME/.local/state/agentos"
export AOS_VOLUME_ROOT="$(mktemp -d "$HOME/.local/state/agentos/volume.XXXXXXXX")"
make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=restore AOS_SUPERVISOR_SLOTS=3 AOS_RESTORE_TAKEOVER=writing
```

For the pre-dispatch control use a different empty private root and
`AOS_RESTORE_TAKEOVER=commit`. In both cases the producer verifies the
cold guest's synchronized write and exit before publishing its disk.
The producer holds the local directory lock across quorum release.
Wait for exit zero and use the final guardian receipt. Set `F` to
the printed evidence directory. Keep this receipt in a trusted
location separate from the volume. The manifest alone is insufficient.

```sh
export AOS_VOLUME_PIN="$(jq -er '
  select(.passed and .cleanup.scratch_removed and .cleanup.children_remaining==0) |
  .evidence.recovery.cold.volume.manifest_sha256' "$F/result.json")"
make qualification-checkpoint-volume
```

This launches a new process, private switch and QEMU ARM board using
only verified copies of the saved boot pair and volume. The fresh
Buildroot shell must read the marker at 3 MiB, verify the previous
generation sector at 5 MiB and hash all sequential records starting
at 8 MiB. It must fetch a distinct HTTP payload and synchronize the
next generation marker. After exit the controller compares the entire
disk against the expected single-sector change, rechecks the input,
then publishes the next generation. For subsequent runs set `F` to
the latest successful restart evidence directory and use

```sh
export AOS_VOLUME_PIN="$(jq -er '
  select(.passed and .cleanup.scratch_removed and .cleanup.children_remaining==0) |
  .evidence.volume.manifest_sha256' "$F/result.json")"
make qualification-checkpoint-volume
```

## Failure drills

* With a current trusted pin, run `make qualification-checkpoint-volume AOS_VOLUME_FAULT=before-rename`.
  Expect failure, SIGKILL in the guardian receipt and a
  `volume_interrupted` event after guest exit. The previous generation
  remains current. Retry without the fault and with the same pin.
* While one restart holds the directory lock, start another from a
  separate checkout with the same root and pin. Require lock denial
  before a board or switch launches. After publication the previous
  pin must fail even with the lock free.
* On separate disposable copies, remove a component, link it to another
  file, change a disk byte or change a boot image. Require a failed
  receipt before launch. Never repair a damaged generation by editing
  its manifest or selecting an older disk automatically.

## Publication and recovery boundary

The [store](../../xtask/src/qualification/handoff/checkpoint/volume.rs)
anchors operations to the open root directory. The highest contiguous
`gen-N` directory is current. A hole, unexpected name or incomplete
current generation blocks restart. Each manifest binds the instance,
generation, preceding manifest digest, boot hashes, disk digest and
record count. Only the current disk and boot images are staged. A
successor must match the preceding manifest digest.

Publication syncs private files and the staging directory, renames
the directory without replacement and syncs the parent. Interrupted
`.stage-*` directories are ignored and may contain sensitive data.
Keep them private pending operator review. A crash after rename can
leave a new generation without a trusted success receipt. Stop and
reconcile against independent records in that case. A guest sync on
the working copy becomes a retained lab result only after publication.

The operator authorizes a local restart by invoking this scenario with
the trusted receipt. The advisory lock serializes cooperating processes
on one directory. It cannot fence an independent copy, a malicious
host user, a different physical host or a rollback of both storage and
receipts. The original etcd quorum is gone. The workload uses a cold
guest with new connections and no preserved RAM. These tests cover
process termination. Power loss, physical durability, arbitrary guest
filesystems and distributed writer admission remain unqualified.

## Move a cold volume in the Linux lab

Start with a **disposable copy** of a successful generation one through
seven. Retain its independently trusted pin. A successful transfer
permanently retires that source copy. The source advances even if a
later transfer fails. Use a fresh private parent and absent destination.

```sh
LAB="$(mktemp -d "$HOME/.local/state/agentos/move.XXXXXXXX")"
cp -a --reflink=auto "$AOS_VOLUME_ROOT" "$LAB/source"
export AOS_VOLUME_ROOT="$LAB/source" AOS_VOLUME_DEST="$LAB/target"
unset AOS_MOVE_LOSS AOS_VOLUME_FAULT
make qualification-checkpoint-volume-move
```

After success set F to the printed evidence directory and run a new
process against the destination.

```sh
export AOS_VOLUME_PIN="$(jq -er '
  select(.passed and .cleanup.scratch_removed and .cleanup.children_remaining==0) |
  .evidence.destination.volume.manifest_sha256' "$F/result.json")"
export AOS_VOLUME_ROOT="$AOS_VOLUME_DEST"
make qualification-checkpoint-volume
```

The [controller](../../xtask/src/qualification/handoff/checkpoint/volume/move_lab.rs)
reserves the instance in a new local three-member etcd cluster. After
the origin guest writes and exits, sender and receiver threads use
loopback TCP with fresh, mutually pinned OpenSSL certificates. The
receiver requires AOSVOL01, a big-endian u64 generation and the exact
64-byte ASCII digest. Newest first, each generation carries four
u64-length-prefixed files in fixed order. Limits are 4 KiB for the
manifest, exactly 64 MiB for the disk and 256 MiB each for loader and
system image. Allow up to eight generations plus working copies. The
receiver checks the entire parent chain and each file before fencing.

The origin lock protects publication of a synced retired.json. After
unlock the ordinary recovery path must refuse this root. The controller
binds the new pin to the quorum transaction, discards the successful
etcdctl process's reply unread and checks the resulting owner, audit
and fence by quorum. This tests lost application response handling.
Network timeout during the write remains separate. After a no-replace
rename the destination lock stays held and .incoming blocks independent
admission until the guest writes, exits and quorum releases ownership.

Run on new copies with AOS_MOVE_LOSS set to staged, commit or published
to kill the worker after staging, after ownership confirmation or after
destination exit before release. Expect guardian failure and zero
remaining children. Try both roots with qualification-checkpoint-volume.
The destination remains under .incoming-* for the first two cases.
Keep both roots private and offline after failure. Never remove markers
to force admission. The disposable quorum dies with the lab. A durable
external authority and independent fencing are prerequisites to recovery
from this ambiguity. The trusted operator, controller, local filesystem,
etcd members and TLS keys share one host. Disk copies can bypass local
locks. No RAM, vCPU, device state or TCP connections move in this drill.

### Trial ledger · December 20, 2026 Pacific

See [filtered receipts](dec20/volume-move.jsonl) and [source and local
receipt hashes](dec20/volume-move.sha256). Linux, QEMU 10.2.1 virt-10.2
TCG Cortex-A57, ARM seL4 Buildroot, etcd 3.5.16, OpenSSL 3.5.5 and
Rust 1.98.0. Each trial began on a fresh copy of the generation two
volume from trial other in [the preceding series](dec20/volume.jsonl).
Use the Make commands above with an outer 360 s move timeout and 160 s
restart timeout. The first compile lacked Debug on the shared deadline
wrapper. The first executable trial (move) failed its interruption
assertion. Its combined error lost the underlying cause. No target was
published. After adding a bidirectional TLS close and separate checks,
trial second verified the exact 1 MiB short frame and empty receiver,
then transferred and validated 446,190,199 file bytes in 1,078 ms.
The whole run took 75,750 ms including quorum faults and two boots.
These elapsed times do not measure live guest downtime.

Quorum readback showed revision 7 after discarding txn-9. The source
advanced to generation three, destination to four and an independent
process read four and wrote five in 25,161 ms. All three guests
verified the same seven-record digest and made fresh HTTP requests.
No guest ran on a second physical machine. The successful trial preceded
the addition of a test-only header and lock regression. Final
cargo test --offline -p xtask passed 250 unit and two integration tests.
make test-host policy-check succeeded with remoteos-sdl unavailable and
its optional test skipped. This change is a Linux lab extension.
No new kernel or hardware gate is claimed.

All three worker SIGKILL injections (staged, commit, published)
terminated without a success receipt. Fresh processes refused all
three retired sources and all three pending destinations before launch.
Only published had a named destination with generation four. The
success path also rejected a separate restart at the retired origin.
All 13 guardians reported scratch removal and zero children remaining.
Surviving-quorum reconciliation remains open.

## Continue under the original quorum

Use the disposable copy procedure above with AOS_MOVE_LOSS unset.
Select one worker crash per fresh copy.

```sh
unset AOS_MOVE_LOSS
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=published
```

Replace published with staged, commit or unconfirmed for the other
cases. The first three successful recovery paths use the same receipt
and restart commands as a normal move. For unconfirmed expect a failed
guardian result with the error “quorum did not acknowledge latest
destination generation”. Require no replacement board, a retired
origin and a destination still pending admission. Keep both offline.

The [custodian and worker protocol](../../xtask/src/qualification/handoff/checkpoint/volume/move_lab/recovery.rs)
keeps the parent directory locked across worker changes. After transfer
and origin retirement, the custodian stages ownership in the original
etcd cluster. A separate worker verifies the pending disk and its
phase-specific authorization. For these four cases it dies at a
recorded barrier when no guest writer remains. The custodian checks the wait status and barrier,
tests that a minority cannot serve the owner read, restores majority
and starts a fresh worker. It never rebuilds the cluster from disk
metadata. The injected point selects a candidate recovery operation.
A wrong choice must fail its disk or quorum checks.

| Worker loss | Required prior state | Recovery |
|---|---|---|
| staged | Source digest staged with no target | Compare and commit the same digest |
| commit | Target owns the transferred generation with no dispatch | Claim the first destination boot |
| published | First guest exited, successor digest acknowledged | Claim the next boot from that exact successor |
| unconfirmed | Guest exited and wrote a successor without acknowledgement | Refuse activation |

The custodian checks the pending head and claims a single-use slot
in a transaction matching owner, audit history, source digest and
preceding dispatch state. The worker independently hashes the pending
manifest, walks the chain, validates disk records and boot assets and
requires a matching read from its assigned key. The slot stays consumed. After another
guest exit the custodian checks the final disk and quorum digest before
release and only then removes the admission marker. Each process keeps
its own events.jsonl with a relative monotonic clock. Use the worker
PID and manifest hashes to correlate the custodian, first-volume and
replacement-volume traces.

Workers now have separate read-only etcd identities under the same
trusted Linux account. The lab assumes a surviving custodian and cooperative
filesystem clients. It does not handle arbitrary worker death while
a guest runs, custodian death, a compromised controller or power loss.

### Recovery results · December 20, 2026 Pacific

[Receipts and selected events](dec20/volume-resume.jsonl) and
[hashes](dec20/volume-resume.sha256) cover the same generation two input,
versions and disposable Linux topology as the cold move series. The
initial staged, commit, published and unconfirmed runs preceded explicit
rollback probes and a dedicated quarantine error. The preliminary
unconfirmed run failed with an unexpected transaction result when etcd
refused the requested dispatch. The final denied trial checked the
specific failed compare and absence of replacement board creation.

The final stage-ok and commit-ok cases resumed generation three, wrote
four and independently booted four to write five. The whole trial killed
the entire lab worker at commit with AOS_MOVE_LOSS instead. Both roots
then refused restart. The denied trial retained a valid generation four
on disk with no acknowledgement. Both roots refused ordinary admission.
The replacement tried and failed to claim both the older generation
and the unacknowledged one.

Host regression used cargo test --offline -p xtask (251 unit and two
integration tests) and make test-host policy-check. The optional
remoteos-sdl check was skipped because its external binary was absent.
No target code changed. Loss during active guest writes remains open.

The publish-ok worker rejected rollback, read the acknowledged
generation four and wrote five. The disk and manifest hashes at four
matched those in denied. Quorum acknowledgement differed. Timing below
uses the custodian clock from confirmed worker reap to release,
including a minority timeout, cold boot, HTTP, disk checks and guest
exit. Each row is a single observation. No TCP continuity or live
migration downtime was measured.

| Trial | Whole run (s) | Reap to release (s) |
|---|---:|---:|
| stage-ok | 70.514 | 30.277 |
| commit-ok | 72.933 | 30.366 |
| publish-ok | 101.676 | 35.925 |

The independent publish-ok reboot verified five and wrote six in
29.428 seconds. All nine positive receipts had the same seven-record
digest, HTTP checks and zero remaining writers. All 19 guardian results
reported scratch removal and zero children. The ten negative receipts
include the preliminary unconfirmed failure, injected losses and
deliberately denied restarts. The published hashes cover the final
source, including the explicit rollback and quarantine assertions.

## Recover from loss during guest writes

Use the fresh disposable copy setup from [the cold move procedure](#move-a-cold-volume-in-the-linux-lab).
Run each scenario on its own copy of the same pinned input. The positive
case needs an unused, zeroed 512-byte sector at 6 MiB. The guest and
host both check this requirement. Use only the qualification disk.

```sh
unset AOS_MOVE_LOSS AOS_MOVE_SCRATCH_FAULT
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=writing
```

Follow the independent restart instructions above on success. For the
negative control use a new copy and the same command with
`AOS_MOVE_SCRATCH_FAULT=extra-sector`. Require the specific failure
“unexplained scratch delta”, no replacement board and both ordinary
restart attempts refused. Keep this copy private and offline.

The [guest exercise](../../xtask/src/qualification/handoff/checkpoint/volume.rs)
checks the generation, record prefix and HTTP response. A bounded
Buildroot loop writes the instance ID and an increasing counter at
sector 12288, calling sync on each iteration. It runs in the guest while
its Linux controller is stopped. The extra-sector control also writes
sector 12289. The [Linux custodian](../../xtask/src/qualification/quorum/supervisor/linux/volume.rs)
must see the board hold the working disk inode and exclude its own
open-file-description lock. It requests the replacement transaction
while the writer lives and requires refusal. It reads the counter again
and requires progress before killing the controller. The board and
switch receive parent-death signals. The custodian waits for SIGKILL
status on all three processes and obtains the lock on the original
descriptor.

The custodian hashes the entire working disk with only the scratch
sector replaced in memory by zeros. Any other change blocks dispatch.
The trusted comparison digest comes from the source generation.
A successful fence consumes a single-use quorum key under the existing
target owner. A replacement dispatch requires that key, the exact
initial digest, no acknowledged successor and an unused replacement
slot. The replacement guest independently hashes the scratch sector
and must see zeros before writing the next generation.

**Durability limit.** The scratch writes are deliberately discarded.
Guest sync flushes a private working copy. A volume generation becomes
recoverable in this protocol only after publication and an independent
quorum acknowledgement. This drill exposes loss of guest-synced data
before that point. It cannot establish write-through guest durability,
a zero recovery point objective, live migration or physical fencing.
The controller dies at a controlled barrier with the writer running.
The counter proves progress across the refused dispatch. It does not
prove an outstanding device request at the instant of SIGKILL.

### Active writer evidence · December 20, 2026 Pacific

The [filtered traces and receipts](dec20/volume-writer.jsonl) and
[checksums](dec20/volume-writer.sha256) use fresh copies of generation
two from the preceding series. Linux hosted three local etcd 3.5.16
members and QEMU 10.2.1 ARM virt-10.2 TCG with the pinned seL4
Buildroot images. The outer host backend uses cache=writethrough
and write-cache=off in [Node::start](../../xtask/src/qualification/handoff.rs).
Those settings cannot make the private copy survive teardown.

| Trial | Counter across denial | Kill to reap of both children | Working disk outside sector 12288 |
|---|---|---:|---|
| writing | 5 to 6 | 20.780 ms | Matched source |
| repeat | 4 to 5 | 10.564 ms | Matched source |
| extra | 5 to 6 | 20.640 ms | Mismatch, refused |

These timings cover local process fencing only. The extra trial
changed sector 12289 and failed before recording a quorum fence or
launching a replacement. The retained source and destination generation
three files compared byte for byte after failure. Ordinary restart at
either root was refused. The published control resumed its acknowledged
generation and the unconfirmed control refused the pending successor.
The initial writing and both controls preceded the extra-sector switch.
Repeat, extra and the final host suite used the source in the checksum
file. The clean host run passed cargo test --offline -p xtask (252 unit
and two integration tests) and make test-host policy-check. The optional
remoteos-sdl test lacked its external binary and was skipped. Only the
Linux qualification harness changed. Further work requires preservation of guest writes.

Both writing trials read generation three on the replacement,
confirmed a zero scratch sector from the guest and advanced to four.
From the live denial event to release took 31.518 and 36.166 seconds,
including the minority test and a full cold guest restart. Whole trials
took 105.497 and 106.091 seconds. These samples do not measure live
migration downtime.

Independent cold boots read generation four and wrote five in both
writing trials. The published control independently advanced to six.
All six positive receipts recorded the same seven-record digest, HTTP
checks and zero running writers. All 15 guardians recorded scratch
removal and zero surviving children, including the nine expected
negative results.

## Preserve synchronized destination writes

This is an opt-in Linux process-loss scenario for the pinned ARM
Buildroot volume. Use a fresh copy of the generation-two input from
the [cold move procedure](#move-a-cold-volume-in-the-linux-lab). Reserve
256 zero sectors starting at 6 MiB for the exercise. Allow an extra
64 MiB in the destination root for the pending writer. Never supply a
production filesystem. The workload is deliberately restricted to this
record format and generation marker.

```sh
unset AOS_MOVE_LOSS AOS_MOVE_SCRATCH_FAULT AOS_JOURNAL_FAULT
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=durable
```

After success use the independent restart commands above. Check the
guest_journal count and digest in replacement-volume/destination/events.jsonl
and the independent restart events. For fault injection add one
AOS_JOURNAL_FAULT assignment to the move command per fresh input.

| Fault | Expected boundary |
|---|---|
| prefix | Damage padding of the first acknowledged record after reaping. Refuse publication. |
| tail | Damage the last observed record beyond the recorded prefix. Refuse publication. |
| unconfirmed | Publish locally and withhold the quorum manifest transaction. Deny dispatch. |

Keep failed roots offline. Preserve .stage-writer/work.raw, the prior
generation, the pending marker and receipts together. Do not clear
markers or choose an older generation. Only a fresh input should be
used to repeat a lab run.

### Block and acknowledgement path

Linux issues writes and synchronization through guest virtio-blk.
[libvmm](../../libvmm/src/virtio/block.c) advertises FLUSH and enqueues
BLK_REQ_FLUSH. The [host-media virtualizer](../../platform/blk-virt/blk_virt.c)
routes flush and barrier to AOS_HOST_BLK_OP_FLUSH. Its RAM-backed
[pump](../../platform/blk-virt/blk_virt_pump.c) has weaker semantics.
The [block service](../../services/block-driver/virtio_blk.c) negotiates
the supported feature mask, submits a VIRTIO_BLK_T_FLUSH chain and
checks used-index progress and device status. The wrapper maps failure
to a queue error. The [QEMU board](../../xtask/src/qualification/handoff.rs)
opens the selected raw image with cache=writethrough and the device
write cache disabled. QMP counters measure the outer disk during the
guest exercise. They cannot attribute every internal IPC or establish
power-loss safety.

The [working disk and journal checks](../../xtask/src/qualification/handoff/checkpoint/volume/journal.rs)
copy the independently verified disk into a new private directory under
the destination. Both the file and directories are synced before boot.
The guest writes a generation sector and sequential, zero-padded
instance records using dd with conv=sync,fsync followed by sync. Its
console must report at least two completed iterations. The final
harness requires at least three outer writes and two flushes during
this interval and checks for block errors.

With the guest running and the worker stopped, the custodian verifies
the canonical prefix, syncs the open file and rereads the prefix. It
records the count and hash in a compare-and-swap under the current
owner, initial dispatch and source fence. This is the lab provider
acknowledgement. It is distinct from individual guest I/O completions.
The same writer must make further progress while concurrent dispatch
is denied. After reaping, the custodian locks the original inode and
validates the exact prefix, contiguous tail, generation marker and all
remaining bytes against the last trusted generation. It publishes the
unaltered disk through the generation store. The next transaction binds
the new manifest and fence to the acknowledged prefix. It cannot be
replayed. Only then can a replacement consume a new dispatch slot.
A complete, canonical record after the prefix may be retained. Its
presence does not establish that the application received a reply.

A subsequent cold move may append to this log. Take the new root and
pin from the independent restart receipt, then use a new private copy
and fresh destination. The entry check needs at least 16 unused record
slots and the transfer accepts up to eight generations. The earlier
scratch-only fault mode must refuse a journal-bearing source before
retirement. Keep all pending copies private, including after success.

This is local durability across loss of the move process and both QEMU
children. The provider verifies a synthetic sequential workload under
one trusted custodian. It cannot protect against loss of the storage
host or quorum, malicious controller access, rollback of all copies or
power failure. No general filesystem write guarantee follows.

### Persistent writer trials · December 20, 2026 Pacific

[Selected events and receipts](dec20/volume-durable.jsonl) and
[source and receipt hashes](dec20/volume-durable.sha256) use Linux,
QEMU 10.2.1 virt-10.2 TCG Cortex-A57, seL4 with the saved Buildroot
images and three etcd 3.5.16 processes on one host. The table shows
individual observations. Flush counts are QMP deltas on hd0.

| Trial | Starting generation | QMP writes / flushes | Prefix recorded before kill | Complete records after reap | Kill to reap |
|---|---:|---:|---:|---:|---:|
| durable | 2 | 5 / 4 | 4 | 5 | 10.452 ms |
| repeat | 2 | 6 / 5 | 5 | 6 | 10.582 ms |
| again | 6 | 6 / 4 | 10 | 11 | 10.916 ms |

The initial durable, prefix, tail, unconfirmed and scratch trials
preceded the explicit flush-count gate and second prefix read. Repeat,
final-tail and final-unconfirmed included those checks. Again,
final-prefix and preflight used the final append implementation.
Preflight refused scratch-only recovery of the generation-six journal
before boot or source retirement. The next move used a separate copy
of that generation-six root with the trusted durable-reboot pin.
Its seven-generation TLS copy transferred and checked 1,041,110,595
file bytes in 1.819 s over loopback. This excludes guest boot,
quorum decisions and recovery. The Linux host suite passed 253 unit
and two integration tests plus make test-host policy-check, with the
external remoteos-sdl binary absent and that optional check skipped.

These historical trials shared the controller identity. See the
[worker authority trials](#volume-worker-authority) for the newer
configuration and voter restart coverage.

Replacement and independent reboot guest digests matched the published
journal in all three positive persistent trials. On the second move,
generations six and seven reported the original five records. Eight
and nine reported eleven. Generation eight matched the fenced working
disk byte for byte. The five original sectors at 6 MiB still matched
in generation ten. The second move took 108.250 seconds end to end,
including three boots and the fault tests. Its independent reboot took
30.213 seconds. No live migration downtime was measured.

All 31 guardian results reported scratch cleanup and zero surviving
children. The eight positive results verified HTTP, zero remaining
writers and the same seven original workload records in the separate
8 MiB region. The 23 negative results comprise preflight refusal,
six injected failures, ten retired-source attempts and six pending
destination attempts.

## Volume worker authority

Follow [the durable writer procedure](#preserve-synchronized-destination-writes)
on Linux. Use a new generation-two copy per run. The ordinary
`AOS_MOVE_RESUME=durable` scenario now includes a full voter restart.
All AOS_MOVE_RESUME cases use the
[worker roles](../../xtask/src/qualification/quorum/roles/volume.rs).
The whole-controller AOS_MOVE_LOSS drill has no replacement worker
and retains the original single-controller path.

| Client certificate | Allowed application operations |
|---|---|
| root | Configure users, grant and revoke roles, read full voter snapshots |
| controller | Read and write owner, instance cooldown, and that instance's audit, fence and move keys |
| volume-first-ID at staged or commit | Read fence/ID/source-1, verify the disk and die without a boot |
| volume-first-ID at other barriers | Read move/ID/initial |
| volume-next-ID | Read move/ID/replacement |

ID is the workload instance. Each phase receives a private directory
with a server trust certificate and only its own client key pair.
The shared supervisor loader uses fixed filenames. The child checks
the actual certificate common name against the expected workload and
phase before probing. The read returns the exact authorized manifest
hash. Test writes try to forge the prefix, claim reaping, grant a
dispatch, acknowledge a disk, mark it done, rewrite the source fence,
release ownership or modify another workload. The worker also attempts
unauthorized reads. Only the specific etcd permission error counts.
A second authorized read must still return the original pin.

The parent verifies denial before granting each role. On the successful
path it revokes the first grant and checks the original key again
before authorizing a replacement. It revokes replacement access before
accepting the result. A worker with only a read grant cannot commit a
move, certify its own death, publish an acknowledgement in etcd or
release ownership. The custodian derives the allowed one-sector change
from the predecessor and compares the entire successor digest, boot
hashes, journal count and record count before acknowledging a normal
worker exit. The active-writer SIGKILL path uses the independent
journal check described above.

During durable recovery the custodian kills the two remaining voters
after the earlier leader-loss test, checks that a linearizable read
fails, then restarts all three with the original data directories.
It requires the original cluster and member IDs, a higher election term,
identical application records including revisions and lease IDs, and
denial of stale operations. It probes the revoked initial certificate
again after restart. Only then does it grant the replacement read.

**Trust boundary of these earlier trials.** The parent retains administrative access. Files,
processes and test certificates share a trusted Linux UID. This
demonstrates per-credential enforcement by etcd. It cannot contain a
hostile process that can read other host credentials, replace the
harness or bypass the file locks. Revocation probes use fresh client
connections. The experiment does not address existing watches or
revocation of information already read.

### Worker and voter evidence · December 20, 2026 Pacific

[Selected receipts and events](dec20/volume-authority.jsonl) and
[checksums](dec20/volume-authority.sha256) use the same private
generation-two input and Linux ARM QEMU topology as the persistent
writer series. Use the Make commands above with staged, commit,
published, unconfirmed, writing and durable recovery. For tail set
AOS_JOURNAL_FAULT=tail on a fresh durable trial. Run
`make qualification-cluster-restart` for the separate whole-board
regression.

Durable, staged, published and unconfirmed exercised the first role
split. Commit, writing and tail added independent successor checking.
Those earlier worker denial events use the fixed credential filename
controller. The volume_principal event identifies the assigned client.
The final checkpoint (staged), ack (published) and restart (durable)
runs validate the certificate common name and use it in denial events.
The final checkout passed cargo test --offline -p xtask (253 unit
and two integration tests) and make test-host policy-check. The
optional remoteos-sdl test lacked its external binary and was skipped.

Both durable runs recovered 13 identical application records. The
new terms were 4 and 5 respectively. In the separate cluster-restart
test seven records survived and the same shell (PID 136) responded
with advancing guest uptime while offline and again after recovery.
The store restoration probe took 7.928 s in that test. These local
measurements do not establish cross-host recovery latency.
Host process isolation remains open.

The final six workers recorded 109 explicit permission denials.
Checkpoint's first worker had one additional denied read because it
could only read the source fence. All eight successful volume trials
and eight independent reboots verified HTTP, zero writers and the same
seven-record digest. Unconfirmed and tail refused recovery. Ten retired
sources and both pending targets rejected ordinary restart. All 31
guardian results, including cluster-restart, confirmed scratch cleanup
and zero remaining children.

## Linux process boundary for volume recovery

Use the preceding AOS_MOVE_RESUME procedures with
[Bubblewrap](https://github.com/containers/bubblewrap) installed at
/usr/bin/bwrap. The tested host package is 0.11.1 (LGPL-2+ in the
Ubuntu copyright file), invoked separately. The target images are
unchanged. The harness depends on the Ubuntu merged /usr layout,
permitted nested user namespaces during setup, private PID namespaces,
procfs visibility from the custodian, and Linux
[pidfds](https://man7.org/linux/man-pages/man2/pidfd_open.2.html).
Keep TMPDIR=/var/tmp. The launcher expects Bubblewrap's monitor,
namespace init and payload process tree. Requalify package changes.
There is no fallback to unrestricted execution if setup fails.

The [custodian](../../xtask/src/qualification/handoff/checkpoint/volume/move_lab/recovery.rs)
publishes the destination name after dispatch using RENAME_NOREPLACE.
The pending marker still blocks ordinary startup. Each
[worker](../../xtask/src/qualification/quorum/supervisor/linux/jail.rs)
gets its own process tree, procfs, temporary directory, IPC namespace,
device view and output slot. It can append a new generation. Existing
entries are individually mounted read-only, including the admission
marker. Only the scoped client files are mounted from the credential
set. The worker receives the real host paths of the two privileged
keys and host PIDs of the custodian and a voter for negative probes.
Before each guest or crash barrier it requires ENOENT for the keys,
absent proc entries and ESRCH for signal zero, no effective capabilities
and EROFS on write-open of every prior disk and the marker. It can
still read those disks. The controller bounds worker output reads and
rejects symbolic links, extra hard links, pipes and oversized receipts.

For active writers the custodian retains the disk descriptor, verifies
the holder and advancing counter, signals the stopped supervisor by
pidfd and requires exit readiness on both QEMU pidfds. It checks the
wrapper exit code, collects an adopted namespace init in that process
group and requires the exclusive disk lock before replacement. The
outer guardian still treats unexpected adopted children as failures.
The stopped supervisor barrier and role checks assume cooperative lab
code. The worker can corrupt pending data, exhaust host resources or
forge its own logs. The host network including abstract sockets remains
shared for loopback communication. No network confinement, distinct
host UID, protection against hostile host processes, autonomous
multi-host fencing or additional seL4 assurance follows. The origin
board and the ordinary single-controller path remain trusted.

### Namespace trial ledger · December 20, 2026 Pacific

[Filtered events and guardian receipts](dec20/volume-jail.jsonl) and
[source and local evidence hashes](dec20/volume-jail.sha256) retain
the development failures first. Trial durable omitted the read-only
guest profile directory and the first worker failed before guest start.
Restart, staged, tail-old, published, durable2, writing, commit and
unconfirmed-old exposed namespace init processes to guardian cleanup.
Two also detected their intended data faults. None qualify as passes.
The final implementation sets the custodian as a subreaper for every
phase and bounds collection by process group and timeout.

Trial final used AOS_MOVE_RESUME=durable. The 446,190,199-byte loopback
copy took 893 ms. The provider acknowledged five synchronized records
and recovered six. The 15.551 ms kill-to-collection interval excludes
the subsequent exclusive lock check and all reboot time. Voters
restored 13 unchanged keys at term 4. The replacement read generation
four and published five. Tail rejected damaged record five before
replacement. Unconfirmed rejected a successor without quorum approval.
These are local cold starts with visible guest restart and loss of
connections.

Checkpoint (staged), ownership (commit), ack (published), scratch
(writing) and final (durable) passed, followed by five independent
HTTP and record readback boots. All seven retired sources and both
pending targets refused restart. Twelve workers passed confinement
probes. All 21 final guardian receipts had empty adoption lists, no
remaining children and removed scratch. The clean clone passed
cargo test --offline -p xtask (254 unit and two integration tests)
and make test-host policy-check. The optional remoteos-sdl binary was
absent. The earlier OS gate and ongoing soak use other revisions.
The remaining shared network remains open.

## Private volume worker network

Run the same AOS_MOVE_RESUME procedures with network namespaces enabled
for Bubblewrap. In addition to the preceding file and PID boundaries,
each worker now starts inside a fresh network namespace with loopback.
The private switch still uses filesystem Unix sockets and restricted
QEMU user networking. No TAP, host routes or firewall changes are
required. The Linux origin board and custodian retain the host network.

The [relay](../../xtask/src/qualification/quorum/supervisor/linux/link.rs)
connects the worker's private TCP listener to one filesystem Unix
socket under /client. Only the custodian selects the remote end, the
already chosen voter API address. No address, executable or file
descriptor is accepted from the worker as a routing instruction. The
two relays copy bytes. TLS authentication remains between etcdctl and
the actual voter. The listener in the worker binds the original IP
and port to preserve server certificate checks.

Before opening the private listener, require a different network
namespace inode and connection refusal from the API address and a
custodian-owned abstract Unix listener. The host probes the API first.
The worker must then pass both authenticated reads and all negative
etcd operations through the relay. Drop its local TCP listener before
guest launch. In the original trials at 581e328c3a the Unix socket remained a grant until
worker exit. The parent stops forwarding before role revocation.
The harness handles one stream at a time, limits each side to 48
connections, checks a six-second deadline and a 1 MiB byte threshold
between polling iterations, and uses one-second socket I/O timeouts.
A failed or truncated exchange cannot satisfy the RPC checks.

This adds a trusted host-side forwarding thread. It bounds the
application path to the quorum but still allows a worker to waste
its own grant and send malformed traffic to the selected API. Neither
host-wide resource quotas nor a general production network policy
are established. This does not isolate other qualification modes.

### Private network results · December 20, 2026 Pacific

[Selected events](dec20/volume-network.jsonl) and
[hashes](dec20/volume-network.sha256) cover the same Buildroot guest
and generation-two input as the namespace tests at bfbec18d57.
An initial build tried to access a private quorum field. Address
selection now stays inside quorum. The first durable and staged
launches placed Bubblewrap options after the executable. The CLI
rejected both. The corrected command places all isolation options
before /xtask. See the local move-first.stderr files for those errors.

The first concurrent host test suite reported a busy lock during
pending marker validation (254 passed and one failed). The exact
holder was not established. A fork can transiently retain the same
open file description. The revised test uses independent inodes and
checks the specific reason for each rejection. Production locking
is unchanged. The emulator runs preceded this test-only edit.
Three subsequent cargo test --offline -p xtask runs each passed
255 unit tests and two integration tests.
The QEMU build's recovery.rs SHA-256 was
b4e2f12c458820c1992a56d3bc8b6b60fb73fd4129e9c03d9d15599a7b2fe2b7.
Make test-host policy-check passed with the optional external
remoteos-sdl check skipped.

Twelve workers refused both direct connections and completed their
authorized and denied operations via the selected voter. Final
(durable), checkpoint (staged), ack (published), ownership (commit)
and scratch (writing) each passed followed by independent reboot.
Tail rejected record five. Unconfirmed blocked dispatch. Seven retired
sources and two pending targets refused ordinary restart. The 21
final receipts had no adopted or remaining children and scratch was
removed. Namespace inode values can recur after teardown.

Final took 113.518 s including setup, faults and cold boots. The
446,190,199-byte loopback transfer took 757 ms. The active-writer
kill-to-collection interval was 15.670 ms. Voters preserved 13 keys
at term 6. The replacement guest independently read six records with
the recovered journal digest after a five-record acknowledgement.
This measures cold recovery. Live migration pause and physical
network continuity remain unmeasured. Relay interruption testing
remains open.

## Remove voter access before guest launch

The [startup protocol](../../xtask/src/qualification/quorum/supervisor/linux/grant.rs)
adds a private control socket per worker. The client signals readiness
(R), waits for permission to check the volume pin (G), runs the existing
authorized reads and negative probes, closes its TCP listener, removes
the credential copies and reports verification (V). The custodian ends
forwarding, revokes the role, confirms a fresh read fails with a
permission error, removes the exported client directory and signals
boot permission (B). The client checks that its mounted directory is
empty and voter.sock is absent before the crash barrier or board launch.
An error or unexpected byte stops the protocol. T reports an etcdctl
deadline error. F reports other verification failures. Only T counts
for a planned relay failure. The protocol is specific to the lab.
A cooperative supervisor enforces the launch sequence. Previously
read information cannot be revoked. The custodian and voter hosts are
trusted and the private sockets grant no remote capabilities.

Use the [volume transfer setup](#volume-worker-authority) with a fresh
generation-two copy per invocation, a new destination and the trusted
source pin. Use etcd 3.5.16 and /usr/bin/curl (tested 8.18.0) on Linux.
The two during-read cases use the voter's mTLS metrics endpoint with
the private administrator identity and no proxy or curl configuration.
They briefly stop the other surviving voter by pidfd in the disposable
lab and resume it on success or error. No other clients should access
this lab. The counters are per endpoint, not per workload.

```sh
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=durable
# Each following invocation needs a separate copy and should exit nonzero
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=durable AOS_RELAY_FAULT=before
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=durable AOS_RELAY_FAULT=during
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=durable AOS_RELAY_FAULT=saturated
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=published AOS_RELAY_FAULT=next-during
```

Require the specific guardian error "relay loss denied worker admission",
a matching relay_fault_verified event, role revocation, board_absent
for the affected slot, no unexpected adopted children and removed scratch.
The initial dispatch transaction can already have committed. Do not
clear the pending marker, replay a consumed dispatch or start a retired
source. Verify the destination still matches the last acknowledged
manifest and disk. Reject ordinary startup on both sides. The remaining
manual quarantine is intentional until an independent custodian can
reconcile actual storage, ownership and process death.

### Relay fault results · December 20, 2026 Pacific

[Receipts and selected events](dec20/volume-grant.jsonl) and [source
and evidence hashes](dec20/volume-grant.sha256) cover the same Linux
etcd and ARM QEMU setup. Initial compilation caught two byte-slice
arguments where the gate expected single bytes. During, before,
saturated and durable tested the initial handshake. Final, staged and
tail added explicit credential removal. The last five trials use the
stricter timeout and replacement checks and correspond to the listed
source hashes.

|Trial|Observation|
|---|---|
|early|Closed forwarding in 190 microseconds before the read.|
|full|48 idle Unix connections open. Shutdown took 19.505 ms. This tests a bounded queue of abandoned clients, not maximum kernel backlog.|
|interrupt|The voter counted 13 Range RPCs started and 12 handled before the disconnect.|
|next|The first board published generation four. The voter counted 27 Range calls started and 26 handled. No replacement board launched. Independent manifest and disk hashes still matched the first receipt.|
|confirmed|Four provider acknowledgements, five journal records read by the replacement, 13 unchanged keys after restart at term 5. The full exercise took 118.124 s including setup. Process collection took 16.455 ms.|

All four final cut cases timed out on the authenticated read. All
failed slots recorded revocation and no board. No test assumes a
remote supervisor can prove host death from a timeout. The optional
external remoteos-sdl test was unavailable. The clean host checkout
passed cargo test --offline -p xtask (256 unit and two integration
tests) and make test-host policy-check. Recovery from an unused grant
under a surviving custodian remains open.

Across all variants, four recovery and reboot pairs passed. The
damaged tail rejected record six. Twelve retired sources and eight
pending destinations refused startup. All 36 guardians reported empty
adoption lists, zero remaining children and removed scratch.

## Recovery after a refused first launch

The opt-in retry scenario exercises an initial transfer followed by a
failed permission read. It requires the same live custodian throughout.
The default [relay loss tests](#remove-voter-access-before-guest-launch)
still quarantine the disk. There is no command to force promotion.

Use a separate fresh source, destination and pin for every invocation
with the same setup as the preceding section. AOS_MOVE_RESUME=retry
requires AOS_RELAY_FAULT=before, during or saturated. On success use the
destination receipt for the ordinary independent restart procedure.

```sh
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=retry AOS_RELAY_FAULT=during
# Example negative case on fresh inputs
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=retry AOS_RELAY_FAULT=before AOS_UNUSED_FAULT=ambiguous
```

The [supervisor](../../xtask/src/qualification/quorum/supervisor.rs)
distinguishes a verified refusal from a general failure. Only the
expected deadline report followed by successful revocation, credential
cleanup, worker exit code one, process group collection and an absent
board directory qualifies. The custodian has never sent the boot byte.
Neither an unexplained exit nor a network timeout alone qualifies.

The [custodian](../../xtask/src/qualification/handoff/checkpoint/volume/move_lab/recovery/unused.rs)
holds the pending lock while checking the generation count, contents
and entire pinned lineage. It verifies a fresh denial for the first
identity. A replacement request without the unused record must fail.
A conditional transaction records the exact digest once, requiring
the same target owner, source fence and single original dispatch, with
no competing writer prefix, reaping, acknowledgement, completion or
replacement. The repeated write must fail. After minority refusal and
ownership recheck a separate transaction compares the same evidence
and consumes the replacement slot. Stale digests and duplicate
dispatches must fail. The original worker never regains its role.
The replacement checks the disk and its own grant. Only after grant
removal can the first destination guest start.

These checks assume cooperative lab programs and a trusted Linux host.
They establish no remote death certificate or exactly-once guarantee.
After loss of the custodian or residual uncertainty, preserve both
roots and the evidence for offline reconciliation. Do not clear
.incoming, retired.json or the consumed slot.

### Unused dispatch results · December 20, 2026 Pacific

[Receipts and selected events](dec20/volume-unused.jsonl) ·
[Checksums](dec20/volume-unused.sha256). The first seven scenarios
precede the two additional SIGKILL injections and the explicit
ambiguous_admission diagnostic. Crash, ambiguous and confirm use
the listed sources. The host suites in both clean clones passed
cargo test --offline -p xtask (257 unit, two integration tests)
and make test-host policy-check with the optional remoteos-sdl absent.

|Trial|AOS_MOVE_RESUME|AOS_RELAY_FAULT|AOS_UNUSED_FAULT|Observed boundary|
|---|---|---|---|---|
|retry, confirm|retry|during|unset|One fresh replacement boot after the refused read|
|saturated|retry|saturated|unset|Same recovery after 48 abandoned clients|
|generation|retry|before|generation|An extra generation directory prevented certification|
|dispatch|retry|saturated|dispatch|Controlled error after recording the replacement slot|
|crash|retry|during|crash|Custodian killed after dispatch, two adopted processes collected|
|ambiguous|retry|before|ambiguous|Worker killed before reporting timeout, grant revoked and no retry|
|closed|durable|during|unset|Ordinary timeout policy still denied recovery|
|durable, published|durable or published respectively|unset|unset|Original writer and publication recovery paths passed|

Confirm took 82.186 s including the 901 ms local transfer. The voter
saw 13 Range calls and 12 completions at interruption. Only the second
worker received a boot permit and it published generation four.
Every negative case retained byte-identical manifest, loader, image
and disk files for generations one through three. Neither ordinary
source nor pending target startup was permitted. Crash left no
scenario receipt. The independent guardian recorded SIGKILL and
collected both remaining voters. Persistent control state after full
lab teardown remains open.

All five independent reboots passed and advanced the generation.
All ten retired sources and five pending destinations refused startup.
All 30 guardians removed scratch and reported zero children remaining.

## Reopen a stopped voter set

Use a disposable generation-two copy as in [the cold move](#move-a-cold-volume-in-the-linux-lab).
Stop **before** its first Make command. Keep the same absolute source
and destination paths for all three invocations. Reserve a private
local filesystem with space for scratch, the disks and about 415 MiB
for the three stopped voters. Keep the six loopback addresses and
ports free between runs. Use the same etcd build (3.5.16 here).
Keep the guardian results under separate trusted custody. A hash
taken from inside the volume or voter root cannot authorize recovery.

```sh
unset AOS_RELAY_FAULT AOS_JOURNAL_FAULT AOS_UNUSED_FAULT AOS_VOTER_PIN AOS_MOVE_RESUME
mkdir -m 700 "$LAB/voters"
make qualification-checkpoint-volume-move AOS_MOVE_RESUME=durable AOS_VOTER_MODE=park
```

Set P to the printed evidence directory after successful exit.
In a shell with the original paths still exported, run

```sh
set -e
checked_result() {
    jq -er 'select(.passed and .cleanup.scratch_removed and
      .cleanup.children_remaining==0 and .cleanup.reaped==[]) | .evidence' "$1/result.json"
}
parked=$(checked_result "$P")
vp=$(printf '%s' "$parked" | jq -er 'select(.released==false and .parked.voters_running==0)|.parked.voter_pin')
dp=$(printf '%s' "$parked" | jq -er '.parked.volume_pin')
make qualification-checkpoint-volume-move AOS_VOTER_MODE=open AOS_VOTER_PIN="$vp" AOS_VOLUME_PIN="$dp"
```

Set R to the new evidence directory. Audit before any direct reboot.

```sh
released=$(checked_result "$R")
rp=$(printf '%s' "$released" | jq -er 'select(.released and .voters_running==0)|.release_pin')
latest=$(printf '%s' "$released" | jq -er '.destination.volume.manifest_sha256')
make qualification-checkpoint-volume-move AOS_VOTER_MODE=audit AOS_VOTER_PIN="$rp" AOS_VOLUME_PIN="$latest"
make qualification-checkpoint-volume AOS_VOLUME_ROOT="$AOS_VOLUME_DEST" AOS_VOLUME_PIN="$latest"
```

The [park protocol](../../xtask/src/qualification/handoff/checkpoint/volume/move_lab/recovery/park.rs)
records the fenced writer and journal head in the original quorum.
The [voter store](../../xtask/src/qualification/quorum/persist.rs)
waits for every process to exit before copying its database, WAL and
snapshots. The private directory includes retired controller and
peer keys for negative TLS probes. Treat it as sensitive. Active
signing and admin keys stay in scratch. The only leased record
excluded from history comparison is the workload cooldown.

A fresh controller checks pins, root identities, both volume chains,
the journal and voter inventory before syncing an exclusive claimed
file. It starts the same members with fresh credentials, requires
a later election term and compares the persistent records including
their revisions. Admission checks the owner and fence in the same
transaction as the single-use opened record. After guest verification
and release, audit starts temporary copies of the stopped voters,
checks the absent owner, release audit and final disk digest together,
then verifies the original inventory again. It launches no guest.

On a separate disposable run add AOS_MOVE_LOSS=opened to the open
command to kill the controller just after that transaction. Preserve
both roots, voters and receipts on failure. Never delete claimed,
clear retirement, promote a pending volume or infer writer death from
a lease. A consumed restart with no trusted release needs independent
reconciliation. This lab assumes a trusted Linux host, operator and
guardian. Rolling back the entire machine and the external pins,
copying the roots to an independent host, or bypassing advisory
locks defeats this model. No remote fence, power-loss guarantee,
guest RAM continuity or network continuity follows from cold restart.

### Stopped voter evidence · December 20, 2026 Pacific

[37 receipts and selected events](dec20/volume-voters.jsonl) ·
[source and local evidence checksums](dec20/volume-voters.sha256).
Twenty successes, sixteen expected refusals and one injected SIGKILL.
All guardians removed scratch and counted zero children remaining.
The earlier park series preceded release audit, control preceded
the old WAL test, and rollback added a real earlier stopped set.
Sealed and frozen include the stricter lease check. The opened
fault switch was added between their park and open invocations.
The listed final sources apply to live, verified and crash.
The trial label live refers to a cold guest restart.

|Trial|Observed result|
|---|---|
|sealed|87.811 s to park generation four. An earlier inventory with different WAL bytes was refused.|
|live|35.110 s for reopen through release. Term 4 to 5, 13 records. Wrong owner denied, correct owner accepted once, replay denied. Guest HTTP and five journal records verified.|
|verified|8.797 s for private copy audit. Term 5 to 6, 16 records, stale controller denied, release verified and original inventory unchanged.|
|live-reboot|28.216 s, same journal digest before generation six publication.|
|bad-pin, stale-disk-pin, missing, old-disk|Wrong voter pin, stale head, removed database and substituted earlier disk denied before voter launch.|
|bad-release, stale-release|Wrong release pin and subsequent standalone disk advance denied audit.|
|crash, lost-replay, lost-source, lost-dest|Three adopted voters reaped after SIGKILL. Consumed claim, retired source and pending destination denied further launch.|
|ordinary, restart, roles|Durable recovery without park, cluster restart and scoped role regression passed.|

These are elapsed scenario times. No planned migration pause was measured.
Clean clone cargo test --offline -p xtask passed 258 unit and two
integration tests. make test-host policy-check passed with optional
remoteos-sdl skipped. No new OS gate or hardware test was run for
the host harness. Independent post-claim fencing remains open.

## Recover a witnessed controller loss

This Linux-only lab permits a single recovery from a **controlled stop
after opened and before replacement dispatch**. The original
AOS_MOVE_LOSS=opened crash remains ineligible. Arbitrary controller
death, a lost guardian or an ambiguous dispatch must stay quarantined.

Start a fresh [park](#reopen-a-stopped-voter-set) and extract vp and dp
using the previous commands. Substitute the following for open. The
first invocation must fail. Set W to its printed evidence directory.

```sh
if make qualification-checkpoint-volume-move AOS_VOTER_MODE=open \
    AOS_MOVE_LOSS=witness AOS_VOTER_PIN="$vp" AOS_VOLUME_PIN="$dp"
then
    exit 1
fi
```

Read the guardian result from independent trusted custody. Never derive
a restart pin by hashing stopped.json or witness.json in the voter root.

```sh
set -e
wp=$(jq -er --arg vp "$vp" --arg dp "$dp" '
  select(.passed==false and .error=="scenario terminated without receipt"
    and .cleanup.owner_lost==false and .cleanup.guardian_lost!=true
    and .cleanup.worker_status=="signal: 9 (SIGKILL)"
    and .cleanup.children_remaining==0 and .cleanup.scratch_removed
    and (.cleanup.reaped|length)==3
    and (.cleanup.reaped|sort)==.witness.reaped_voters
    and .witness.phase=="opened" and .witness.park==$vp and .witness.head==$dp)
  | .witness.pin' "$W/result.json")
make qualification-checkpoint-volume-move AOS_VOTER_MODE=recover \
    AOS_VOTER_PIN="$vp" AOS_VOLUME_PIN="$dp" AOS_WITNESS_PIN="$wp"
```

Use the successful recovery evidence as R in the release audit and
standalone reboot commands above. Do not retry if recovered exists.
The guardian can publish a witness only after observing SIGSTOP on
its own child, checking the staged voter history against the pinned
park, matching the live children, killing the controller and collecting
exactly the observed children through ECHILD. The guardian keeps the
observed record in memory and hashes the stopped stores after cleanup.
It does not connect to etcd or grant permission to launch.

The next controller validates the original roots and volume chains,
the external guardian pin, membership, history and inventory. It
consumes the local recovery slot before reopening the voters with
fresh identities. The reopened quorum must reproduce the observed
history. A conditional transaction advances opened from version one
to version two with the witness digest under the existing owner,
fence, acknowledgment and absent replacement conditions. The ordinary
replacement dispatch and role revocation still apply.

Trust extends to the host OS, same-UID processes, controller,
guardian, original and renewed credential provisioning and receipt
custodian. The staged history comes from the trusted controller and
is checked again against actual voters after restart. The probe keys
are copied into the private voter directory just before the controlled
stop and can still be valid until those voters die. Keep that directory
private throughout. A second failure after consumption requires
independent reconciliation. No physical host death can be inferred.

For separate negative runs substitute orphan, late or unguarded for
witness. These add a live child, commit a replacement dispatch, or
kill the guardian respectively. Require no witness in the result and
no replacement board. Preserve each failed lab separately.

### Witness evidence · December 20, 2026 Pacific

[26 receipts and selected events](dec20/volume-witness.jsonl) ·
[Checksums](dec20/volume-witness.sha256). Twelve successes, nine
expected refusals and five deliberate process deaths. All individual
guardians or fallback launchers recorded empty child sets and scratch
removal. The cleanup regression passed early owner, worker, booted
owner and guardian loss with an unrelated sentinel surviving.

The base and negative trials began with the previous park implementation.
The first witness and orphan trials checked record count at stop and
exact history at recovery. The final sources check exact history twice.
Late and unguarded used that final observer. The full final run parked
in 86.917 s, stopped and collected three voters, then reopened 14 records
from term 5 in term 6. The owner mismatch and second transition failed.
Continued completed the ARM guest checks and generation five release in
39.280 s. Verified audited the released copy in 8.003 s. The retired
source refused startup. Standalone reboot reached generation six in
30.716 s. These are scenario times, with no guest uptime guarantee.

The first recovery refused the wrong witness pin, earlier disk and
missing database before voter startup. Replay after release failed.
Orphan collected four children. Late had already dispatched and failed
the history comparison. Neither issued authority. Killing the guardian
also produced no witness. Recovery with missing witness files failed
on both late and unguarded. Substitution of another successful witness
and matching pin into the late lab failed the original park comparison.

Clean clone cargo test --offline -p xtask passed 258 unit and two
integration tests. make test-host policy-check passed with optional
remoteos-sdl absent. Host harness only, no OS gate or physical claims.
A single-command gate remains open.

## Run the guardian recovery series

On Linux use the [generation one procedure](#produce-generation-one)
through the first successful qualification-checkpoint-volume restart.
Stop at generation two. Set F to that restart's evidence directory and
keep AOS_VOLUME_ROOT pointed at the same private local store. Use a
fresh shell without other move, voter, witness or fault settings.
Allow at least 4 GiB free in local temporary storage for a lab run.
No physical devices are involved.

```sh
set -e
pin=$(jq -er 'select(.passed and .cleanup.scratch_removed and
  .cleanup.children_remaining==0 and .evidence.volume.generation==2)
  | .evidence.volume.manifest_sha256' "$F/result.json")
make qualification-witness-series AOS_VOLUME_PIN="$pin"
```

The [series](../../xtask/src/qualification/handoff/checkpoint/volume/move_lab/series.rs)
takes a nonblocking exclusive lock and verifies the input chain. It
transfers both generations into a new private store through the same
local TLS transport used for cold handoff. A separate launcher and
guardian run each step with a 360-second launcher deadline. The parent
checks exits, result contents, adopted children, receipt hashes and
volume lineage. A nonzero child exit is expected only for a specific
denial or the witnessed controller death.

Require a successful series result and eleven validated steps in
events.jsonl. Each child field names the corresponding sibling evidence
directory. The final event confirms a second input check and removal
of the private lab. If the series fails after allocation, retain the
directory identified by private_series for investigation. It contains
sensitive guest data and credentials. Do not publish it, treat a
partial run as authority or reuse it as input. On a timeout inspect
the named child guardian result for cleanup before touching scratch.
The series does not install an image, continue live execution, or
establish distributed fencing.

### Recovery series evidence · December 20, 2026 Pacific

[Outer and child receipts](dec20/witness-series.jsonl) ·
[Sources and local evidence checksums](dec20/witness-series.sha256).
The first run finished ten steps in 170.913 s. The final source adds
the missing voter database case and requires exact agreement with
the guardian's recorded controller PID and three distinct voter PIDs.
The untrusted, empty and busy controls failed before any child launch
in 34, 36 and 36 ms respectively. Busy ran against the same locked
input while the final series was executing.

The clean build passed 259 Rust unit tests and two integration tests
with cargo test --offline -p xtask. make test-host policy-check passed
with optional remoteos-sdl absent. The host-only series did not rerun
the OS gate. Storage-side revocation of an already connected writer
remains open.

Confirm completed all eleven steps in 177.373 s. The cold recovery
command took 35.648 s, the read-only release audit 8.562 s and the
standalone reboot 31.528 s. The guest reached generation six. Both
successful series removed their private labs. All 21 child receipt
hashes matched the parent events. Independent SHA-256 readback of
all eight original files in the final input copy matched the pre-run
values. These are full scenario durations, not migration downtime.

## Exercise storage-side revocation

Use Linux and the same private, trusted generation-two ARM input as
[the guardian series](#run-the-guardian-recovery-series). The journal
area must still be empty. Use a local filesystem with flock, directory
sync and atomic rename support, and short private Unix socket paths.
Keep at least 3 GiB free for the disposable copy and boot files.
The original remains locked for the trial. A successful exit removes
the disposable disks, grant files, QEMU drive configuration and sockets.
Only use disposable lab data. Keep evidence private on failure.

The host needs a C compiler, OpenSSL headers, nbdkit and its plugin
headers, and libnbd development files. Tested with Ubuntu 26.04
amd64 packages nbdkit and nbdkit-plugin-dev 1.46.2-1ubuntu2,
libnbd0 and libnbd-dev 1.24.2-1ubuntu1. The [nbdkit plugin
API](https://libguestfs.org/nbdkit-plugin.3.html) runs our test
provider in the server process. The [libnbd write
API](https://libguestfs.org/nbd_pwrite.3.html) drives the fault
clients. QEMU uses its [Unix socket NBD
backend](https://www.qemu.org/docs/master/system/images.html).
Ubuntu package copyright manifests identify the principal nbdkit
license as BSD-3-Clause and libnbd as LGPL-2.0-or-later. These
dependencies stay on the Linux test host, outside the boot images.

The trial used an extracted package directory. Use an existing
installation or run this in a fresh shell with the other ARM
qualification prerequisites already on PATH.

```sh
set -e
pkg=$(mktemp -d)
(
  cd "$pkg"
  apt-get download nbdkit nbdkit-plugin-dev libnbd-dev libnbd0
  for deb in ./*.deb; do dpkg-deb -x "$deb" .; done
)
export PATH="$pkg/usr/bin:$PATH"
export LD_LIBRARY_PATH="$pkg/usr/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export C_INCLUDE_PATH="$pkg/usr/include${C_INCLUDE_PATH:+:$C_INCLUDE_PATH}"
export LIBRARY_PATH="$pkg/usr/lib/x86_64-linux-gnu${LIBRARY_PATH:+:$LIBRARY_PATH}"
```

Set F to the trusted generation-two restart evidence. Keep
AOS_VOLUME_ROOT exported. No device node is required.

```sh
pin=$(jq -er 'select(.passed and .cleanup.scratch_removed and
  .cleanup.children_remaining==0 and .evidence.volume.generation==2)
  | .evidence.volume.manifest_sha256' "$F/result.json")
make qualification-storage-epoch AOS_VOLUME_PIN="$pin"
```

The [controller](../../xtask/src/qualification/handoff/checkpoint/volume/epoch.rs)
transfers the pinned chain over local TLS, stages the disk, and
generates two independent 32-byte random grants. The
[provider](../../tests/platform/epoch_provider.c) checks the local
peer UID and export credential at connection time. Each connection
keeps that grant. Every read, write and flush rechecks it under an
exclusive lock held through the operation and write synchronization.
Rotation checks the current value under the same lock, syncs a
replacement file, renames it and syncs the directory. The lock file
itself stays in place across renames. An operation already holding
the lock can finish before the switch. A buffered request waiting
outside it must recheck authority. Throughput is bounded by this
serialization and per-write fdatasync.

The provider pins the gate and the selected backing file before
accepting clients. Every newly opened descriptor must match the
pinned device and inode. Under the gate the provider checks both
names, file types, sizes, link counts and owners before I/O and
before reporting success. Only the grant and admitted writer files
rotate. A [replacement regression](dec25/storage-identity/README.md)
covers retained and new connections. Run `make test-epoch-identity`
with the storage prerequisites above.

Never exchange the gate or disk under a running provider. On an
identity mismatch stop dispatch, isolate the affected volume,
reap the provider and all writers and inspect both files against
the committed journal and generation. Treat any interrupted write
as uncertain until reconciled. Only start a fresh provider after
confirming the authoritative disk and sole owner. The provider does
not lock the directory against an administrator. A concurrent rename
can race an in-flight operation and no check rolls back issued writes.
A new provider trusts the initial paths supplied by the controller.

The [libnbd clients](../../tests/platform/epoch_probe.c) use separate
processes during transfer. A controlled barrier pauses a poison
write to record three before the lock. The successor writes the real
third record, releases the barrier, waits for the old client's
denials and writes the fourth. The controller checks the provider's
peer PIDs and offsets. A freshly started server with a read-only
backing descriptor must return EIO without changing any disk byte.
A further restart accepts only the new grant. The guest sees
virtio-blk with the same 64 MiB capacity. After the guest exits the
controller reaps the provider, compares the full disk, publishes
generation three and performs an independent raw-disk boot.

This gate uses one trusted Linux UID. A hostile same-UID client could
read grant files, manipulate the gate, open the raw disk or inspect
QMP. The active export name is a bearer credential. Never send it
over a public listener. The exercise assumes the controller and
filesystem do not roll back. It tests provider SIGKILL with completed
writes and a backing write error, leaving torn writes, power failure,
remote fencing, hostile host administrators and ownership changes
during a live guest outside this claim.

### Storage epoch evidence · December 20, 2026 Pacific

[Receipts, selected events and provider logs](dec20/storage-epoch.jsonl) ·
[Source and raw log hashes](dec20/storage-epoch.sha256) ·
[Ubuntu package hashes](dec20/storage-epoch.packages).

The initial plugin load failed because the lab name contained an
underscore. Changing it to aos-epoch passed plugin discovery. First
used two connections from a single test process and passed the guest
and disk checks before the provider PID assertion existed. Observed
and split failed that new assertion. The latter used separate client
processes. Both requested a 512-byte marker change, but the provider
logged a 4096-byte write. The [block layout](../../platform/include/platform/blk_layout.h)
specifies 4096-byte transfers. The final check requires exactly that
size at 5242880 from the live QEMU PID and still verifies the entire
disk against the expected 512-byte sector update.

Fixed and repeat-ok used the listed sources. Both passed malformed
authority refusal, separate old and new writer processes, buffered and
late request denial, the injected backing error, restart with unchanged
authority, five guest journal records, guest HTTP, the synced marker
and the standalone reboot. Elapsed times were 56.642 s and 57.052 s.
Both generation-four disk digests matched. A separate original input
hash check passed. These timings include two cold boots. The unchanged
whole-board handoff regression took 62.826 s. All six guardians
reported zero remaining children and removed scratch.

Clean clone cargo test --offline -p xtask passed 260 unit and two
integration tests. make test-host policy-check passed with optional
remoteos-sdl absent. These host-only changes did not rerun the OS gate.

## Revoke an active guest storage grant

Use the same private generation-two input, trusted pin and NBD
dependencies as [storage-side revocation](#exercise-storage-side-revocation).
Also prepare the [local three-voter prerequisites](runbook.md).
The original store is locked for the trial and only a private TLS
copy is modified. No host disk device, KVM or network bridge is used.

```sh
make qualification-storage-epoch AOS_VOLUME_PIN="$pin" AOS_STORAGE_HANDOFF=transfer
```

The [handoff controller](../../xtask/src/qualification/handoff/checkpoint/volume/epoch/handoff.rs)
reserves capacity under the source identity. The ARM Buildroot guest
syncs a generation marker and two journal records over virtio-blk.
The provider holds the next 4096-byte request at offset 6299648
outside the file lock. The controller checks the provider PID log
and disk, then records a single intent in etcd binding the workload,
original manifest, current disk and successor grant. Only then can
the controller rotate the provider owner under the lock.

The provider releases the held request to its authority check. The
test requires a refusal attributed to the still-running QEMU PID
and the same disk digest. After killing and waiting for the source,
a separate libnbd process checks refusal of the old grant, reads
the generation and journal via the new grant, flushes and hashes
all 64 MiB through NBD. The controller requires that digest to match
the pre-rotation disk. It verifies the complete guest delta against
the pinned predecessor and publishes generation three locally.

Two voters become unavailable during a linearizable owner read.
The successful path waits for restored quorum. It discards the commit
reply and confirms the owner, audit and fence in a fresh transaction.
A separate single-use activation transaction requires those ownership
and fence conditions plus the original intent and the corresponding
storage acknowledgment. Missing acknowledgment, wrong digest and
replay must all fail. The replacement cold boots on the same NBD
provider under the successor grant, reads the two records, checks
HTTP, syncs generation four and exits. Only then can the controller
release the reservation.

For each failure drill use the same command with a different
AOS_STORAGE_HANDOFF. Require nonzero exit, zero remaining children,
scratch removal and no top-level source launch. The original board
logs are under origin. The replacement uses the top-level source
label because it is a fresh boot.

|Setting|Injected event|
|---|---|
|before, after|Kill controller immediately before or after the owner switch|
|crash|Kill provider with the old guest write held|
|error|Return EIO on the successor read|
|corrupt|Flip one byte at 12 MiB outside the journal on the private copy|
|minority|Abort after the minority read times out, even after the stopped voter resumes|
|acknowledged|Kill controller after recording storage acknowledgment and before activation|

Quarantine here means no replacement gets launched and the guardian
collects the private processes and scratch. It does not restore this
disposable quorum after controller loss. The storage client and
controller are trusted lab processes on the same host. The controller
records the readback digest in etcd. The provider has no independent
quorum credentials. This path deliberately loses guest CPU state,
memory, connections and the denied write. It exercises a cold restart
with a controlled fault, without a live migration or remote fencing
claim.

### Active writer evidence · December 20, 2026 Pacific

[Receipts and selected events](dec20/storage-handoff.jsonl) ·
[Source and evidence hashes](dec20/storage-handoff.sha256).
Pilot, cut-before and cut-after preceded whole-disk NBD readback.
Io-error and death preceded the explicit source transfer-size and
PID assertion. The other runs used the listed implementation. The
label live identifies a running writer during revocation. Both
successful boards in that run were fresh boots.

|Run|Observed behavior|
|---|---|
|before, after|Controller SIGKILL on either side of rotation. Guardian collected five children in each case.|
|cut-ack|Controller SIGKILL after acknowledgment. Guardian collected four children.|
|crash, error|Provider SIGKILL or failed read prevented staging.|
|other-byte|Different successor digest after changing a single byte at offset 12582912.|
|quorum|The linearizable read timed out in the minority. Restoring quorum did not authorize a replacement in this negative run.|
|legacy|Original storage epoch test and independent reboot passed in 54.603 s.|

All negative runs checked for absence of a replacement launch and a
storage permit. The provider and guest logs are kept separately from
the source controller events. The NBD client hashes the entire disk
before publication. The trusted controller computes the receipt from
the intent, returned digest and guest journal hash.

Live and confirmation completed in 73.226 s and 76.176 s. The interval
from observing the denied source write to checking the journal in
the replacement was 31.181 s and 33.355 s respectively. It includes
the deliberate minority timeout and cold boot. It does not measure
transparent migration downtime. Both runs denied missing and wrong
acknowledgments, accepted exactly one activation and refused replay.
The generation-four disk hashes matched. All 15 guardians reported
zero remaining children and removed scratch. Independent SHA-256
checks of each original input copy passed.

Clean clone cargo test --offline -p xtask passed 260 unit and two
integration tests. make test-host policy-check passed with optional
remoteos-sdl absent. No full OS gate or physical test ran for these
host-only changes. Follow-up work covers
binding storage revocation to retained guest execution state.

## ARM v7 fenced move

On Linux use the ordinary checkpoint-fp-move setup and the nbdkit and
libnbd development dependencies from the storage epoch test. This test
creates a new 64 MiB disposable file. No volume generation, retained
checkpoint or physical disk is required. Leave AOS_KEEP_CHECKPOINT
unset. The FP test uses an instrumented AArch64 image, Buildroot, one
guest and two QEMU boards on one host with a private switch and three
disposable etcd members.

```sh
make qualification-checkpoint-fp-move
make qualification-checkpoint-fp-fenced
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=before
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=after
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=missing
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=mismatch
```

The last four commands must exit nonzero. Check the printed evidence
directory for each. Require scratch_removed and zero children_remaining
in result.json. In events.jsonl reject any commit or dispatched phase
in a negative run. For before and after require storage-controller-loss
at that side of rotation and a killed worker. For missing and mismatch
require verified-before-activation, then a failed target-2 transaction
with staged-1 still the owner. An unrelated timeout fails the test.

The [controller](../../xtask/src/qualification/handoff/checkpoint/volume/epoch/fenced.rs)
holds a second libnbd connection from before source boot. Source QEMU
uses a private NBD export. After guest suspension and QMP stop, require
durable writes by that QEMU PID at 1 and 8 MiB. Rotate to an unissued
grant under the provider lock, reject a second rotation by the old
owner and require the connected probe to receive EPERM for write,
flush and read. A fresh connection with its original grant must fail.
Compare the complete disk before and after denial, across the copy
and after source reap and provider teardown.

The [cut](../../xtask/src/qualification/handoff/checkpoint/import.rs)
includes instance, image, disk, ABI, RAM, CPU, device, interrupt and
FP digests, counter frequency and virtual time. The source fence stores
nbd-v1- followed by that cut. Before writing the storage receipt try
both a controller using the ordinary digest and one requiring storage.
Both promotions must fail. Create fence/INSTANCE/storage-1 once under
the exact staged owner and source fence. Reject duplicate publication.
The promotion compares both records atomically after receiver readback.
The mismatch trial substitutes a different valid-length digest.

This tests stop-and-copy and the existing HTTP and writer witnesses.
Guest time and network delivery can pause. The host-controlled peer
holds half the response, so the measured receipt interval is specific
to this workload. The single trusted UID can open the raw files and
control the boards and store. NBD grants protect protocol operations
only. A second provider gates writes to the private receiver copy.
The controller gates execution. Its death aborts the ordinary move.
The [supervised variant](#fenced-arm-controller-recovery) runs separately.
No multi-host storage exclusion, recovery of the paused VM, live disk
precopy or cross-ISA execution is established.

### Destination provider and fault cuts

The [receiver grant](../../xtask/src/qualification/handoff/checkpoint/volume/epoch/destination.rs)
uses its own private directory, lock, random credential and Unix
socket. The controller populates the disk while paused. The standby
can read it for boot. The provider checks the current credential for
each operation. For writes it also requires the peer PID published
after promotion. Compare QMP backend identity, the provider's actual
open inode in /proc, the retained file descriptor and a complete
64 MiB libnbd readback. Before admission the receiver must be paused
and off the switch. After commit check again, then atomically compare
the target owner, tagged source fence, matching storage receipt and
unused destination record in etcd. Record the receiver PID and cut,
reject replay, then publish the synced local writer file by a
non-replacing hard link. A second client with the read credential
must still fail to write. A trusted host can bypass these checks.

A monitor write on the actual source connection after revocation
and on the actual receiver connection before grant and after revocation
targets the marker sector. Require a new provider denial for that PID,
offset and length and an unchanged disk hash. An empty QMP reply alone
proves nothing. These probes deliberately risk corrupting disposable
files if enforcement fails. Never attach persistent data to this lab.

After writer stop, pause the receiver, verify its complete NBD digest
and require provider sync coverage of the 2 MiB marker and all new
512-byte records. Rotate the grant, require denial on a retained
connection and on reconnect, then quit QEMU and stop the provider
before releasing ownership. The ordinary final disk reconstruction
still compares every byte. A PID identifies a live local process only.
The guardian and private namespace must outlive the clients. Neither
the PID nor the bearer credential is a remote principal.

Run these additional negative tests on the same setup.

```sh
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=committed
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=granted
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=damaged
```

All three must exit nonzero with a commit event, no dispatch, no
successful destination write and clean guardian teardown. Committed
and granted must end at the corresponding destination-boundary event
with SIGKILL. Only granted should have a destination-writer phase.
Damaged changes the last disk byte after commit and must fail the
standby digest comparison before the grant. Never infer permission
to resume from a commit record left by one of these fault scenarios.

For a receiver with the seven-service period profile and native IPC
pressure run the following variant.

```sh
make qualification-checkpoint-fp-fenced AOS_RECEIVER_IPC=1 AOS_RECEIVER_PERIOD=seven
```

Require the native_ipc progress and denial counters in result.json.
Evaluate application_ms separately even on functional success. The
writer shutdown witness now checks up to six times at one-second
guest intervals for two additional acknowledged records. The outer
console deadline is 40 host seconds. Require the reported prior and
total counts, the complete increasing sequence and disk reconstruction.
A completed writer without this evidence fails the run.

### Exercise a busy ARM source

Use the same private Linux setup as the [fenced move](#arm-v7-fenced-move).
The first two commands should return zero. The third kills the controller
on purpose and must return nonzero.

```sh
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=busy
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=busy-cancel
make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=busy-loss
```

The provider holds one real QEMU journal write before its owner check.
It times out with an I/O error after 4500 ten-millisecond waits.
The controller must observe the queue marker before requesting suspension.
The [VMM](../../platform/guest-vmm/guest_vmm.c) first reads the registers
and interrupt state. Its [block probe](../../platform/blk-virt/vmm_virtio_blk.c)
distinguishes unavailable or already quiescing devices from outstanding
work. It restores admission on return. The rejected guest export
remains invalid, including when a previous FP bank is still in the page.
The controller reads the refusal word only after suspension acknowledgment
and ABI checks. It never constructs an import from that partial state.

For busy require source-write-held, export-refusal with block-busy,
release and source resume. Only a later fully eligible snapshot can
proceed. Require held-write-verified for the source PID before revocation
and verify the complete disk and acknowledged records after transfer.
For busy-cancel the request stays pending through 12 refusals. Release
only after source resume, discard the receiver and verify the original
shell, FP state, disk and writer progress. Revoke the source after its
exit. For busy-loss require SIGKILL before releasing the request. Never
dispatch after loss. Check zero remaining children and scratch removal
on every run. No physical storage recovery is implied.

## Fenced ARM controller recovery

Use the [fenced move prerequisites](#arm-v7-fenced-move). Leave
AOS_KEEP_CHECKPOINT, AOS_FP_RELOAD, AOS_RESTORE_LOSS, AOS_CUSTODY_LOSS
and AOS_RESTORE_TAKEOVER unset. Use an isolated Linux account and
private scratch with room for the original, sealed and replacement
copies. The recovery harness reserves a third slot. Each command starts
its own three-member mTLS etcd cluster with disposable credentials.

```sh
make qualification-fp-recovery AOS_FP_RECOVER=committed
make qualification-fp-recovery AOS_FP_RECOVER=granted
make qualification-fp-recovery AOS_FP_RECOVER=intent
make qualification-fp-recovery AOS_FP_RECOVER=dispatched
make qualification-fp-recovery AOS_FP_RECOVER=missing
make qualification-fp-recovery AOS_FP_RECOVER=damage
```

The first two cases require an independently admitted epoch 3
replacement. Intent and dispatched must return a successful refusal
with ambiguous_dispatch_denied and no replacement execution. Missing
withholds provider evidence from the validator. Damage truncates a
private sealed RAM copy. Both must exit nonzero before authorizing
epoch 3. Never retry these failures by deleting ownership records.

Inspect worker/events.jsonl for the original guest and events.jsonl
for the surviving custodian. Correlate on the instance, cut digest
and provider receipt. The custodian keeps its own voter processes
and observes the controlled failure point before killing the worker.
After reaping the old QEMU processes, NBD provider and any retained
probe, it rotates the old export and removes the old writer. An
independent NBD client must fail to reconnect with the previous grant,
then read the full disk and fail to write with the new read-only access.
A matching operator log alone cannot authorize another execution.

For this suite, activated refers to the replacement. A dispatched
original receiver may have executed even when activated is false.
Treat the activation key as irreversible. The owner retained in an
ambiguous trial describes the decision just before the disposable
cluster is destroyed. In a persistent deployment the guest would
remain unavailable pending a separately proven recovery protocol.

The recovery clock starts immediately before killing the stopped
controller. Dispatch includes reaping, storage retirement, new board
boot, validation, quorum and activation. Fresh HTTP includes the
guest challenge and a new connection. Full recovery_ms includes
subsequent workload checks, orderly shutdown and release. None of
these intervals includes controller failure detection or time already
spent moving the original workload. Do not compare them directly with
the five-second planned move target.

### Unannounced controller failure

The [supervised setup](#fenced-arm-controller-recovery) also supports
external fault injection. Use a Linux host with pidfd support. Run
one scenario per private build tree at a time.

```sh
make qualification-fp-recovery AOS_FP_RECOVER=race-writer
make qualification-fp-recovery AOS_FP_RECOVER=race-publish
make qualification-fp-recovery AOS_FP_RECOVER=race-dispatch
make qualification-fp-recovery AOS_FP_RECOVER=race-activate
make qualification-fp-recovery AOS_FP_RECOVER=race-retire
make qualification-fp-recovery AOS_FP_RECOVER=writer-reply
make qualification-fp-recovery AOS_FP_RECOVER=dispatch-reply
```

The custodian watches for the sealed manifest and registers the
two boards, provider and controller while the owner is staged.
A linearizable transaction checks the source and storage fences
and spare slot. Cluster admission has already killed one of the
three original voters. Require exactly the other two voter PIDs
outside the controller subtree, before injection and after reaping.

The first five modes apply random delays after observing a writer
request, published writer file, dispatch request, logged dispatch
intent or final disk readback launch. The last two target successful
etcdctl output before the worker logs the decision. A missed reply
window is a failed experiment. The timing files select when to kill.
They do not prove what committed. Inspect unannounced-loss and
quorum-readback in events.jsonl for actual timing and decisions.
Only the last unterminated line of the dead worker's log can be
discarded. Every completed line must parse.

Require the old provider and QEMU processes to be gone, the
original disk inode to remain locked by the custodian and all
adopted helper processes to be reaped. A fresh provider must deny
the retired credential and deny a write by the readback client.
If activation is recorded, retain ownership without a volatile
restart. On the recoverable path the retirement transaction must
still compare all decisions, the sealed cut and both revisions.
If any condition changes during reconciliation, fail closed.

## Sequential ARM process failures

Use the same Linux host, ARM image, storage tools and private network
as the unannounced controller test. Each command creates a new instance.

```sh
make qualification-fp-recovery AOS_FP_RECOVER=dual-before
make qualification-fp-recovery AOS_FP_RECOVER=dual-reply
make qualification-fp-recovery AOS_FP_RECOVER=dual-retired
make qualification-fp-recovery AOS_FP_RECOVER=dual-admitted
make qualification-fp-recovery AOS_FP_RECOVER=dual-grant-reply
make qualification-fp-recovery AOS_FP_RECOVER=dual-writer
make qualification-fp-recovery AOS_FP_RECOVER=dual-rewrite
make qualification-fp-recovery AOS_FP_RECOVER=dual-activation-reply
make qualification-fp-recovery AOS_FP_RECOVER=dual-intent
make qualification-fp-recovery AOS_FP_RECOVER=dual-write
```

The observer kills the controller after publication of the epoch 2
writer and requires no activation. It fences the export before starting
the custodian. Inspect worker/events.jsonl, custodian/events.jsonl and
the top-level events.jsonl separately. Transaction numbers are local
to each process. Match the instance and cut across all three.

|Second kill trigger|Acceptance|
|---|---|
|Retirement request before commit|Observer must win retirement exactly once|
|Observer commits retirement before replying|No matching custodian receipt. Duplicate retirement fails|
|Early NBD readback|Replacement dies before admission. Revoke and retry on a fresh board|
|Epoch 3 commit|No writer or activation. Retain owner and capacity|
|Grant committed, reply withheld|Quorum writer present, no local publication or dispatch. Retain ownership|
|Writer publication|Correct PID and no activation. Revoke and deny retry|
|[Writer publication followed by identical put](dec24/delegated-grants/README.md)|Fence the export, refuse retirement of the rewritten grant and retain recovered-3 with no activation.|
|Activation committed, reply withheld|No dispatch receipt or execution retry. Require an unchanged disk|
|Activation intent|Preserve decision even without confirmed execution|
|First observed provider sync|Require a longer contiguous journal and full disk reconstruction|

For every replacement provider inspect second-fence/events.jsonl and
retired.log. Require denial of the previous export credential and
identical local and NBD hashes. Only the first three cases may dispatch a
new receiver and release the slot. A missing decision, changed cut,
unexpected trigger window or failed child cleanup invalidates the run.
Keep failures for analysis. Never manually delete admission or activation
keys to force recovery. The guardian removes the private lab after each
trial, including the retained owner of a refused recovery.

### Roles during sequential loss

Use a disposable x86-64 Linux build account and TMPDIR=/var/tmp. Require
Landlock ABI 6, seccomp filtering and the etcd 3.5 TLS tools. Keep the voter directory
outside the checkout and build input trees. The dual profiles require
these checks automatically. Other storage recovery profiles retain
their original client configuration.

|Actor|Authority during the trial|
|---|---|
|Observer|Provisions roles as root, uses a separate observer identity for owner, slot and this instance's cooldown, audit, activation and fencing records|
|fp-initial|Read owner and spare slot. Request the four fixed observer operations. No direct store writes|
|fp-custodian|Read owner and spare slot. Request retirement, admission, writer and activation from the observer. No direct store writes|

Inspect delegated and revoked events in order. Each worker checks for
inherited quorum descriptors and tries opening five keys both directly
and through /proc/self/root. Each also submits an unauthorized slot
mutation. A timeout or connection failure cannot count as a permission
denial. Check worker/controller-isolation.json and custodian/custodian-isolation.json
against the instance. For all post-admission deaths require the three
admission_peer decisions false, true, false in the **observer** log.
The observer now records the recovery admission transactions. No
second admission is allowed after an ambiguous response.

### Initial controller placement

The same nine commands also invoke the placement service. Look for
source-build.log and receiver-build.log at the top level. The observer
builds the first image before starting the controller and the second
after the initial guest boots and the slot reservation succeeds. Both
workers treat the checkout as read-only except for their own evidence
subdirectories. Keep the tool directories separate from writable
scratch. The isolated controller uses the system clang and lld for the
small guest workload in its evidence directory.

For stopped copy require four entries in events.jsonl in order, Reserve,
Stage, Commit and Writer. Each requires one successful placement-status
transaction. Check the source and storage fences on Stage, the
receiver disk and pinned seal on Commit and the registered PID on
Writer. Confirm that writer publication follows the recovered decision.
The client's quorum-readback writer_reply flag describes direct etcd
receipts only. Use the observer placement record for this protocol.

Each worker must report thirteen denied puts, four protected input checks,
five direct and five procfs key denials, and successful signal and
namespace probes. If a probe or status read fails, abandon the private
trial. Preserve the evidence and let the guardian clean up. Never grant
a writer or repeat a mutation to force the next transition.

### Recovery decisions

Check the observer log for foreign-caller-denied before retirement.
Match recovery_request records to the pinned cut and receiver PID.
A committed request with interrupt true means the observer killed
the custodian before allowing a reply. No matching recovery_status
may appear. Otherwise require a recovery-status transaction and
a recovery_status entry after reconnect. The request and status
records have different names from the placement entries.

In dual-grant-reply verify writer=true and intent=false in the
result and writer=false in the second-fence event. The result records
quorum authority. The event records local publication. In
dual-activation-reply verify writer=true and intent=true with no
dispatch-intent or dispatched event in custodian/events.jsonl.
In both cases inspect the raw disk digest and the denied duplicate
and stale transactions. Never turn the missing receipt into a new
permit.

### Cancellation before the source fence

Run `make qualification-fp-recovery AOS_FP_RECOVER=dual-cancel`.
The controller holds a source write across twelve failed export
attempts. Check the worker log for busy-source-resumed, the verified
write and fp-source-resumed. The observer must see no fence and
accept only Reserve, Cancel and Release. Release requires the source
process to have exited and the old storage connection to deny writes,
flushes, reads and reconnects. Check for dropped replies and guarded
status reads. The final transaction checks that owner and slots/3 are
absent and that the release audit record matches cancelled-1. No
custodian should start. If this happens during a requested controller
loss trial the trial must still fail because the fault was never injected.

### Controller loss after direct v7 pre-copy

Use the [fenced controller setup](#fenced-arm-controller-recovery) on
Linux with private scratch for another 2 GiB source backing file.
Use three slots. Leave retention, stage, reload and custom refresh
limits unset. Use separate checkouts for overlapping trials. Each
invocation uses its own supervisor, board processes, providers and
three mTLS voters.

```sh
export AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file
make qualification-fp-recovery AOS_FP_RECOVER=committed
make qualification-fp-recovery AOS_FP_RECOVER=granted
make qualification-fp-recovery AOS_FP_RECOVER=intent
make qualification-fp-recovery AOS_FP_RECOVER=dispatched
make qualification-fp-recovery AOS_FP_RECOVER=race-publish
make qualification-fp-recovery AOS_FP_RECOVER=dispatch-reply
make qualification-fp-recovery AOS_FP_RECOVER=missing
make qualification-fp-recovery AOS_FP_RECOVER=damage
unset AOS_FP_PRECOPY AOS_FP_SOURCE_RAM
make qualification-fp-recovery AOS_FP_RECOVER=granted
```

Run missing and damage separately and expect nonzero results. The final
command is the stopped-copy control. The direct profile requires the
ordinary private transfer. The dual-controller variant uses the
observer protocol below.

On the worker, check two running ram-pass events, advancing journal,
source storage revocation, final frozen pass, source reaping, storage
acknowledgement, staged owner, fp-fence-verified and fp-sealed.
The worker checks the same receiver bytes again before commit. The
supervisor checks the ordered transcript after controller death and
emits supervised-precopy with the frozen digest, page counts, cut
and seal duration. Missing evidence can terminate validation earlier.
The original receiver's partial RAM and the online passes cannot
authorize a restart. No operator archive is accepted.

Require independent storage-custody and quorum-readback evidence.
For committed and granted require a fresh epoch, matching register,
RAM and device readback, FP confirmation, journal progress, a fresh
HTTP request and release. For intent, dispatched or lost dispatch
reply require ambiguous_dispatch_denied and no replacement. For
race-publish use the recorded decision, even if it differs from the
intended injection window. Use the recovery timing boundaries above.
The scratch seal is private to this run and does not survive normal
cleanup. Loss of the supervisor host or voters is a separate fault.

### Split placement for direct v7 pre-copy

On the same Linux qualification host, repeat the dual-loss cases above
with file-backed source RAM and direct transfer. For example, run

```sh
timeout 420 make qualification-fp-recovery AOS_FP_RECOVER=dual-reply AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file
timeout 420 make qualification-fp-recovery AOS_FP_RECOVER=dual-cancel AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file
timeout 420 make qualification-fp-recovery AOS_FP_RECOVER=dual-before
```

For the first command substitute dual-before, dual-retired,
dual-admitted, dual-grant-reply, dual-writer, dual-activation-reply,
dual-intent or dual-write for dual-reply. The third command is a
stopped-copy control. Use a fresh instance each time. A run that
cancels before the requested kill does not qualify that kill.

In the direct transfer require Reserve, Stage, VerifySeal, Commit and
Writer. VerifySeal appends opcode 10 to the local 70-byte protocol.
It carries the staged cut with PID field zero. As for Stage, authenticate
the controller by its socket credentials. Drop the first reply, reject
a stale status request and confirm staged-1 from a fresh transaction.
Check the slot, reservation and stage history, both source and storage
fences, and absence of target audit, writer, retirement and activation.
The worker records fp-fence-verified with observer true before sealing.
The observer independently stages the package and checks the journal
advance, three passes and frozen RAM digest against the worker transcript
before recording placement-precopy-verified. Require image verification
and Commit after that record. Check supervised-precopy after the first
loss, then apply the original second-loss decision table.

In a disposable checkout apply
[the receipt fault](dec21/dualpre-wrong.patch) with git apply and run
dual-before with both pre-copy settings. Require direct receipt mismatch
after VerifySeal, no Commit or Writer, and clean teardown. The fault
changes only the digest reported after receiver verification.

For dual-cancel require two running passes, twelve refusals with a
held write, no frozen transfer, an unsealed replica, source progress
and Reserve, Cancel, Release. No controller kill is expected here.

### Retaining a guest download across controller loss

Use the Linux v7 direct pre-copy setup above, with one private
gateway per instance. Run the first command again with granted,
dual-before, dual-reply and dual-retired in place of committed.
Use the second as the gateway fault and the last as the original
fresh-connection control. Leave other profile overrides unset.

```sh
timeout 420 make qualification-fp-recovery AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_RECOVER=committed AOS_FP_GATEWAY=hold
timeout 420 make qualification-fp-recovery AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_RECOVER=dual-before AOS_FP_GATEWAY=loss
timeout 420 make qualification-fp-recovery AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_RECOVER=granted
```

The observer runs the restricted QEMU user network and the HTTP
endpoint for the whole trial. The initial controller connects to a
private local relay. The observer authenticates the controller PID
and UID, bounds the request to 4096 bytes, checks the instance GET
and forwards only the exact header and first 8192 response bytes.
The controller must observe a nonempty guest file before export.
The remaining bytes stay withheld while the source exits and the
receiver and storage provider are fenced. No TCP state is exported
from the gateway. The guest TCP state travels with the guest.

In events.jsonl match gateway-held to gateway-retained by PID. In a
dual trial also check registered and custodian-children, both worker
revocations, custody-decision and the storage receipts. The second
worker never gets to run the replacement guest in these cases. The
observer checks the original HTTP endpoint for unexpected bytes
before preparing the spare and again after dispatch. Only the admitted
spare attaches to the original gateway target port. It must acknowledge
the 8192-byte suffix and close the download before opening the separate
digest callback connection. Inspect relay.intervals_us.download_tail,
application_us, records.http_retry_seen and connection_preserved in
result.json under evidence. The harness rejects missing or ambiguous
TCP evidence including retransmitted data. A legitimate retransmission
can therefore leave this restricted scenario unqualified.

prefix_hold_us runs from sending the first half until just before
submitting the suffix. It includes source execution before failure.
application_us starts at the first controller kill and ends at receipt
of the digest request. recovery_ms also includes subsequent challenges,
disk verification and release. None measures a production outage bound.

The loss injection kills the gateway after retirement. Require a
nonzero exit, gateway-killed, no replacement admission or fallback
request and clean teardown. Outside this lab a lost gateway needs an
explicit recovery decision. Never clear fencing keys to force retry.
This scenario excludes migration of gateway state between machines,
a remote client, arbitrary live sockets and post-dispatch rollback.

To inject a bad prefix, in a disposable checkout run
`git apply docs/qualification/dec21/gateway-prefix.patch` and repeat
the first command with granted. The patch flips one bit of the first
body byte from the controller. Require wrong first HTTP half before
gateway-held, no promotion and clean teardown. For an invalid option
test use dispatched or dual-admitted with hold, or granted with
AOS_FP_GATEWAY=unknown. Expect rejection before launching voters.

### Preboot a recovery spare

On the retained gateway setup, budget a third 2048 MiB QEMU slot and
its own blank 64 MiB export. The observer and both boards already in
the transfer must fit at once. Use separate private build trees for
concurrent trials. Never reuse a previous instance.

```sh
timeout 420 make qualification-fp-recovery AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_RECOVER=granted AOS_FP_GATEWAY=hold AOS_FP_PREBOOT=1
timeout 420 make qualification-fp-recovery AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_RECOVER=granted AOS_FP_GATEWAY=hold
```

The second command is the cold control. Also run the first with
committed, dual-before and dual-reply. A custodian that starts
another receiver would need separate capacity. The harness rejects
dual-retired and later second losses with preboot. The ordinary cold
profile remains available for those cases.

Inspect the observer's preboot and preboot-ready transactions. Both
require reserved-1, the reservation audit, the same instance and
modification revision on slot 3, no staged audit and no destination
writer for either epoch. Between the transactions verify the image,
boot a new blank receiver, require paused state, disk identity and
hash, and an idle private NIC. Check that the worker has yet to
record a cut. In dual trials registered and custodian-children must
include the same gateway and spare pair alongside the live voters.
The observer retains its own process handles and private directory.

Match recovery-preboot and preboot-reused by slot revision and the
QEMU and NBD process IDs. Require the same execution image as the
sealed package. Check the unchanged blank volume, paused receiver,
idle NIC and absent writer again before staging guest state. Only
after successful admission and dispatch intent can the gateway link
and guest run. Keep all original suffix, memory and journal checks.
Measure dispatch from the first kill. Record preboot time and full
HTTP prefix hold separately.

For a negative run change AOS_FP_PREBOOT to damage to flip the last
byte of the open blank disk after fencing. Expect preboot readiness
lost. In a disposable checkout apply
[the stale revision patch](dec21/preboot-stale.patch) and use the
first command. Expect stale preboot binding without altering quorum.
With an unmodified tree use AOS_FP_GATEWAY=loss and committed to
kill the gateway before restore. Require original gateway lost.
In all three cases check for no spare dispatch or fresh boot fallback
and zero remaining children after guardian cleanup.

### Direct restore into the prebooted spare

Use the same three-slot Linux lab and the retained gateway. Choose
direct to read sealed v7 RAM into the disconnected spare. The last
command is a control using file staging on the same dual loss path.

```sh
timeout 420 make qualification-fp-recovery AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_RECOVER=dual-before AOS_FP_GATEWAY=hold AOS_FP_PREBOOT=direct
timeout 420 make qualification-fp-recovery AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_RECOVER=dual-reply AOS_FP_GATEWAY=hold AOS_FP_PREBOOT=ram-damage
timeout 420 make qualification-fp-recovery AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_RECOVER=dual-before AOS_FP_GATEWAY=hold AOS_FP_PREBOOT=1
```

Repeat the first command with dual-reply, committed and granted.
No new storage or admission modes are implied. In single-loss cases
the observer loads frames after retirement. In dual cases the observer
loads them after the second controller dies and its credentials are
revoked, during private package verification. A later ownership check
can still forbid recovery. No spare writer or activation is requested
by loading the frames.

Match sealed-frames-loaded to recovery-preboot by both process IDs and
to supervised-precopy by cut and RAM digest. Require 256 frames and
536870912 bytes. The original worker seal remains in private storage.
The observer verifies its pin and hashes the exact buffers copied from
its open RAM component. No second ram.bin is created in the spare
directory. All other components use the ordinary verified staging path.

At fp-stage require recovery_readback true and the original spare
QEMU PID. The observer revalidates the whole map and hashes all RAM
from the paused board in guest order while populating its disk.
Require the retained TCP and journal checks described above. In the
ram-damage case require recovery-frame-damaged at frame 255, a readback
digest failure before import submission and no fallback or dispatch.
The stale revision patch also applies with direct and granted.

### Recovery state integrity

Use the Linux direct pre-copy prerequisites below, with a local TMPDIR
and the other optional qualification variables unset. Run all five trials
or select a single case for diagnosis.

```sh
TMPDIR=/var/tmp timeout -k 30 2520 make qualification-recovery-integrity
TMPDIR=/var/tmp make qualification-recovery-integrity AOS_INTEGRITY_CASE=commit-timer
```

The parent receipt reports complete_matrix only after direct, file,
commit-timer, commit-damage and commit-map finish in sequence. Each
child has a 480 second limit and a separate evidence directory beside
the parent. Source refusal or timeout fails the suite. Preserve the
child and its worker logs when diagnosing a failure. A single-case run
never qualifies the full matrix.

On the replacement receiver after epoch 3 commit and disk verification,
the host requests a new VMM export using local mailbox command 12.
Command 13 first changes CNTV_CVAL by one tick through seL4. Both require
a matching v7 execution image. Older images will time out. The VMM
resamples the TCB and vCPU, virtual devices, IRQ queues, distributor
and FP bank while disconnected. Only the trusted FP stub runs on the
guest TCB. It restores borrowed RAM before the final RAM scan.
Require a 505-word match to the verified import adjusted for state 7,
clock translation and CNTVOFF, plus all 4096 distributor bytes.

The raw timer injection below must fail at word 320 after a denied
committed write probe. The suite checks that no recovered writer or
dispatch appears. As in the RAM cases, retain the committed decision.
A successful check is a point observation under trusted QEMU custody.
It excludes neither changes after observation nor host tampering.

```sh
TMPDIR=/var/tmp make qualification-fp-recovery AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_GATEWAY=hold AOS_FP_PREBOOT=commit-timer AOS_FP_RECOVER=dual-reply
```

### Timing recovery from a storage grant

Use a private Linux qualification checkout with the same three voter,
NBD, Buildroot, local scratch and toolchain prerequisites as the
retained-gateway runs. Keep the default integrity matrix above as
a separate regression. Start with a clean qualification environment.
Use independent evidence directories for repeats. The optional scan
requires a prebooted receiver and the retained gateway.

```sh
export TMPDIR=/var/tmp
export AOS_RECEIVER_PERIOD=seven-vmm
for path in direct file
do
  timeout -k 30 540 make qualification-recovery-integrity AOS_RECOVERY_SCAN=compare-parallel AOS_INTEGRITY_CASE="$path" || exit 1
done
timeout -k 30 2520 make qualification-recovery-integrity AOS_RECOVERY_SCAN=file
```

Repeat the final command with fresh workloads. To measure the standard
VMM period use `AOS_RECEIVER_PERIOD=seven` with the same commands.
The child limit remains 480 seconds. Failed cuts, partial matrices
and timeouts are inconclusive for timing. Preserve those directories.

Both intact cases lose the original controller after the provider
grants writes but before dispatch. The observer retains a third 2 GiB
board, a private gateway and the original TCP flow. After reaping
the old processes and checking exclusive custody the observer starts
a scoped file worker alongside provider retirement. File staging copies
the sealed package into a private directory. Direct staging holds the
opened RAM descriptor and copies the other components. The controller
joins both operations. It validates the sealed identity, slot and image
and checks quorum records before installing direct frames. Failure
cannot turn an opened descriptor into a grant. No guest memory is
written by the copy thread.

Here `AOS_RECOVERY_SCAN=file` selects a digest of the stopped receiver's
open memory backing for the first post-import check. It is independent
of how the source RAM arrived. The comparison mode also dumps the same
guest RAM through QMP. Both use guest address order, verify the workload
token and require agreement with the export. The post-commit VMM and
RAM checks and the NBD write probes still run. The three corruptions
retain the original fault points.

The optional seven-vmm profile sets the primary VMM to 2500 µs per
10000 µs, leaves the guest at 25000 per 100000 and uses a larger
refill list for the VMM. Each retains a quarter of its period.
Seven services each use 1000 per 100000. Their scheduling contexts
and the VMM's cost 7168 additional bytes together. Require the unique
serial binding markers and actual native IPC and denial counters.
Repeated scheduling evidence is specific to this QEMU configuration.

Read `evidence.trials[].timing` in the parent result. The windows in
microseconds partition loss to guest callback. Each window ends at
a supervisor event except the final window, which ends at receipt
of the guest digest. The first window includes the joined copy and
retirement. Their individual durations overlap. Never add them to the
window total. The second covers the remaining custody checks, standby
population and frame staging. Import includes the negative submissions.
Readback includes clock translation. Ownership ends at commit, then
revalidation ends after the final RAM digest. Grant ends at writer
publication, activation at dispatch and guest at callback.

Functional pass alone does not certify latency. Require a full matrix,
distinct cuts and `both_callbacks_under_limit` true on repeated
runs. A single-case result has a null aggregate. Each callback
must be strictly below 5000000 µs. This is a controller failure
measurement with a surviving gateway and sealed state. It does not
measure planned migration pause or prove physical failover.

The optional pipeline overlaps RAM writes with hashing. It uses two
2 MiB frame buffers. Only one worker can own a buffer at a time. The
writer reads each frame in guest order, writes it at the validated
offset and passes the buffer to the digest worker. The worker returns
it only after hashing. The writer joins the worker on every return
path. The existing checks still require exact input length, the export
digest, an independent post-import readback and a final RAM scan.

To evaluate a repeat series, set the same schedule and reader for both
runs. Preserve the two printed parent directory paths in `first` and
`second`. Leave the original child directories beside their parents.
Use local paths without whitespace. Unset AOS_RECOVERY_PIPELINE to
measure the serial copy profile separately.

```sh
export TMPDIR=/var/tmp AOS_RECEIVER_PERIOD=seven-vmm
export AOS_RECOVERY_SCAN=file AOS_RECOVERY_PIPELINE=1
timeout -k 30 2520 make qualification-recovery-integrity
timeout -k 30 2520 make qualification-recovery-integrity
RECOVERY_RUNS="$first $second" make qualification-check-recovery-deadline
```

The last command replays each child receipt and phase log. Use all
runs from a series, including misses. It refuses incomplete matrices,
repeated instances or cuts, mixed periods, copy modes or readers, and
a callback at or over five seconds. Complete evidence prints JSON
before a deadline failure. These are trusted local logs. The checker
cannot detect deliberate replacement of a complete evidence tree.
Record build provenance, concurrent load and cancellations separately.

### Recovered RAM before writer admission

Use the Linux direct pre-copy setup above. Recovery owner confirmation
precedes the last disk check. While QEMU is paused in clock-checked
state 7 and its private NIC is idle, the controller rechecks the
distributor and the ordered 256-frame list and hashes 512 MiB from
the receiver. The hash must match the exported RAM digest before it
calls the destination writer admission path. See the [trial
receipts](dec21/committed-ram/README.md).

```sh
export AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_GATEWAY=hold TMPDIR=/var/tmp
timeout -k 20 480 make qualification-fp-recovery AOS_FP_PREBOOT=direct AOS_FP_RECOVER=dual-reply
timeout -k 20 480 make qualification-fp-recovery AOS_FP_RECOVER=granted
```

First unset any inherited AOS_FP_PREBOOT. Require committed-ram-verified
between committed-disk-verified and destination-writer in the outer
events.jsonl. Match the PID, cut and RAM digest to the recovered guest.
Require actual retained TCP completion and journal validation.

Run the following injections individually with the same exports.
Both commands must fail.

```sh
timeout -k 20 480 make qualification-fp-recovery AOS_FP_PREBOOT=commit-damage AOS_FP_RECOVER=dual-reply
timeout -k 20 480 make qualification-fp-recovery AOS_FP_PREBOOT=commit-map AOS_FP_RECOVER=granted
```

Require committed-ram-rejected after the specific injected change,
an idle private NIC, a paused board, a denied provider write probe
and clean teardown. Reject a timeout or unrelated failure. No
destination-writer, dispatch-intent, standby-linked or dispatched
event may appear for the recovery board. Preserve the existing
ownership records. Do not infer that a failed run permits a retry.

## Retain a witnessed cold disk

Use the same private local filesystem prerequisites as above and the
[witnessed loss setup](custody.md#cold-service-after-a-witnessed-release).
Run the producer in a clean environment and wait for a successful exit.
Keep the complete result outside the store. Set F to the printed evidence
directory. The new receipt path differs from the restore takeover case.

```sh
set -eu
export TMPDIR=/var/tmp
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
unset AOS_RESTORE_LOSS AOS_RESTORE_TAKEOVER AOS_VOLUME_PIN AOS_VOLUME_FAULT
export AOS_VOLUME_ROOT="$(mktemp -d /var/tmp/witness.XXXXXXXX)"
timeout -k 15 405 make qualification-checkpoint-supervisor AOS_CUSTODY_LOSS=witnessed AOS_CUSTODY_COLD=1 AOS_SUPERVISOR_PHASE=claimed AOS_SUPERVISOR_SLOTS=2
```

```sh
set -eu
pin=$(jq -er 'select(.passed and .cleanup.scratch_removed and .cleanup.children_remaining == 0 and
  .evidence.stop_revision > .evidence.cold_revision and
  .evidence.recovery.volume.disk_sha256 == .evidence.recovery.recovered_disk) |
  .evidence.recovery.volume.manifest_sha256 | select(test("^[0-9a-f]{64}$"))' "$F/result.json")
timeout -k 12 180 make qualification-checkpoint-volume AOS_VOLUME_PIN="$pin"
```

For another restart retain the new successful receipt and use the usual
generation update above. Omitting AOS_VOLUME_ROOT on the producer leaves
recovery disposable. A retained root must be private, empty and dedicated
to one instance. Never select a pin by inspecting an untrusted store.

The cold controller reserves the root under flock before asking for
ownership. It creates and synchronizes a directory called `.incoming`.
Ordinary readers refuse pending roots. Move recovery requires a regular
marker file and cannot complete this operation. The producer copies the
private guest's checked disk and boot pair after exit, synchronizes the
generation, and binds its manifest digest and start revision together in
the stop transaction. After revocation and a negative authorization
probe, it reimports the generation under the same lock and only then
removes the marker and synchronizes the directory. Treat any unsuccessful
producer or missing receipt as quarantined, including loss between marker
removal and delivery of the receipt. Do not remove markers manually. If configured before launch, use the
[separate decision ledger](#reconcile-after-controller-death) below.

This is a local protocol between cooperating processes. The same UID
or root can bypass it. The temporary voter cluster goes away with the
test. Receipts require independent trusted retention. Reopening the disk
does not restore RAM, CPU state, sockets or unfinished I/O.

## Reconcile after controller death

The optional local decision record covers the interval **after** the
observer has verified the stop transaction, checked that the owner is
empty, revoked the temporary permission, observed denial, and durably
recorded those results. A death before that record leaves the disk
quarantined. The voters used by this test are ephemeral.

Use the [witnessed volume setup](#retain-a-witnessed-cold-disk) with a
new private root and a separate, independently protected empty ledger.
The ledger directory and its ancestors must remain under trusted
operator control. Protect the ledger against replacement and rollback.
Keep its original path with the volume assignment. Never point the
reconciler at a directory supplied by the workload or at a copy from
the volume. Both directories must be absolute, local, owned by the
caller and inaccessible to other users.

```sh
set -eu
export TMPDIR=/var/tmp
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
unset AOS_RESTORE_LOSS AOS_RESTORE_TAKEOVER AOS_VOLUME_PIN AOS_VOLUME_FAULT AOS_COLD_LEDGER
export AOS_VOLUME_ROOT="$(mktemp -d /var/tmp/witness.XXXXXXXX)"
ledger=$(mktemp -d /var/tmp/decision.XXXXXXXX)
timeout -k 15 405 make qualification-checkpoint-supervisor AOS_CUSTODY_LOSS=witnessed AOS_CUSTODY_COLD=1 AOS_SUPERVISOR_PHASE=claimed AOS_SUPERVISOR_SLOTS=2 AOS_COLD_LEDGER="$ledger"
```

To exercise controller death use AOS_CUSTODY_COLD=crash on a separate
new pair. Expect a failing producer and a guardian receipt showing
SIGKILL. For either case run the next command in a new process with the
same two directories. This step never boots a guest.

```sh
timeout -k 12 80 make qualification-checkpoint-volume AOS_COLD_LEDGER="$ledger"
```

Set F to this successful reconciliation's evidence directory. Repeating
the command while generation one remains current returns the same pin.
Only an explicit reader invocation with that pin starts the guest.

```sh
set -eu
pin=$(jq -er 'select(.passed and .cleanup.scratch_removed and .cleanup.children_remaining == 0 and
  .evidence.cold_reconciled and (.evidence.guest_launched | not)) |
  .evidence.volume.manifest_sha256 | select(test("^[0-9a-f]{64}$"))' "$F/result.json")
timeout -k 12 180 make qualification-checkpoint-volume AOS_VOLUME_PIN="$pin"
```

The [reconciler](../../xtask/src/qualification/handoff/checkpoint/volume/cold.rs)
takes exclusive locks in volume then ledger order. The producer writes
a synced temporary decision and publishes stop.json without replacement,
then syncs the directory before opening the disk. The decision binds the
start and stop revisions, workload, first manifest, and device and inode
numbers of the root and pending directory. The reader checks the root,
the marker if present, and the complete disk and boot pair against the
trusted manifest pin. It syncs the root after admission, including on
a repeated read. A new generation, retired source or malformed record
prevents reuse. An interrupted temporary file has no authority.

This is local crash recovery for cooperating processes on stable storage.
There is no signature or remote validation of stop.json. A principal
able to rewrite the trusted ledger, bypass flock, restore snapshots of
both roots or run an independent copy can break the assumptions. Do not
use this as host fencing. If the decision is absent or validation fails,
keep the store offline for review. Do not recreate stop.json from logs.

### Source interrupt retries

Use the same Linux prerequisites as [timed recovery](#timing-recovery-from-a-storage-grant).
Run the spread command twice in independent evidence directories.

```sh
export TMPDIR=/var/tmp AOS_RECOVERY_SCAN=file AOS_RECEIVER_PERIOD=seven-vmm AOS_RECOVERY_PIPELINE=1
timeout -k 30 2520 make qualification-recovery-integrity
AOS_RECOVERY_IRQ=spread timeout -k 30 2520 make qualification-recovery-integrity
AOS_INTEGRITY_CASE=irq-cancel timeout -k 30 540 make qualification-recovery-integrity
```

The default waits 137, 274 and then 411 ms between ordinary retries.
For a completed FP-context refusal with occupied list registers, spread
waits 100 + (37 × attempt modulo 100) ms after resuming. The distinct
offsets sample different parts of the nominal 100 ms period. Host wakeup,
QEMU progress and the guest schedule are independent. Success requires a
fresh suspension and all existing checks. Stop after 12 attempts.

The trusted host logs at most four virtual IRQ numbers per probe from
the private v7 page in worker/events.jsonl. An empty list differs from a
missing sample on block refusal. Numbers identify pending or active
shadow entries at suspension. They cannot establish delivery or track
the identity of individual interrupt occurrences. The IRQ queue count
is separate. Admission span runs from the first suspend request to
the final suspension acknowledgment. Recovery callback timing starts
later at controller loss. Keep the schedules separate during replay.

The standalone irq-cancel case deliberately withholds acceptable cuts.
Require 12 resumes, at least one eligible refusal, an unsealed replica,
a matching source witness, revoked provider access and a released slot.
The child must fail before the barrier with the specific cancellation
diagnostic. A passing negative test cannot count toward a full matrix.

### Guest timer pressure and FIN loss

Use the same QEMU/Linux dependencies and environment as [source interrupt
retries](#source-interrupt-retries). Run the first two commands twice
each, keeping complete directories for each schedule separate.

```sh
export TMPDIR=/var/tmp AOS_RECOVERY_SCAN=file AOS_RECEIVER_PERIOD=seven-vmm AOS_RECOVERY_PIPELINE=1
AOS_RECOVERY_TIMER=250us timeout -k 30 2520 make qualification-recovery-integrity
AOS_RECOVERY_TIMER=250us AOS_RECOVERY_IRQ=spread timeout -k 30 2520 make qualification-recovery-integrity
AOS_INTEGRITY_CASE=direct AOS_RECOVERY_FIN=drop-ack timeout -k 30 540 make qualification-recovery-integrity
AOS_INTEGRITY_CASE=direct AOS_RECOVERY_FIN=drop-ack AOS_RECOVERY_TIMER=250us AOS_RECOVERY_IRQ=spread timeout -k 30 540 make qualification-recovery-integrity
```

The same downloaded AArch64 probe ELF supports an optional second
process. It requests 250 µs nanosleeps until the existing FP control
byte changes. It writes a byte per completed sleep in guest /tmp,
failing at 1 MiB. The count measures wakeups, independent of actual
elapsed time or coalesced interrupts. The original shell must observe
the same PID progressing after recovery and collect both exit statuses
before returning to the prompt. Post-callback sampling adds a guest
sleep to the overall test. Corruption cases never activate a receiver
and require only the pre-cut sample. Replay rejects mixed timer loads.

In the single direct fault trial the host relay reads complete Ethernet
frames on the isolated incoming stream, bounded to 65535 bytes each.
It suppresses the first empty server ACK matching the suffix end and
the next client sequence number. It records that frame before filtering.
The observer must see two otherwise identical FIN/ACKs on the original
download tuple, exactly one matching server acknowledgment after each,
and the second response by the callback SYN. The server ACK and client
sequence use wrapping arithmetic. No reset or repeated download data
is allowed. A second FIN without this proof invalidates the tail.
The original FIN anchors the interval sum. Retry delay is nested within
the FIN-to-SYN interval. Raw sequence and acknowledgment numbers, ports
on the client side and packet contents stay out of the serialized trace.
The single injected trial cannot satisfy the full matrix gate.

### V7 timer maintenance

Use the [loaded guest setup](#guest-timer-pressure-and-fin-loss).
For each schedule run two separate complete matrices, saving every
parent and its child directories. Keep the load and schedule constant
within each replay pair.

```sh
export TMPDIR=/var/tmp AOS_RECOVERY_SCAN=file AOS_RECEIVER_PERIOD=seven-vmm
export AOS_RECOVERY_PIPELINE=1 AOS_RECOVERY_TIMER=250us
timeout -k 30 2520 make qualification-recovery-integrity
AOS_RECOVERY_IRQ=eoi timeout -k 30 2520 make qualification-recovery-integrity
AOS_INTEGRITY_CASE=irq-cancel timeout -k 30 540 make qualification-recovery-integrity
RECOVERY_RUNS="$first $second" make qualification-check-recovery-deadline
```

The v7 source VMM uses private 64-bit word 509, beyond the first
505 transferred words. On an FP context or asserted timer refusal
it publishes an odd value. Once the scheduling context is rebound,
the VMM looks for IRQ 27 in the slot named by a GIC maintenance fault
before libvmm can reuse it. Only successful handling advances the
word to the corresponding even value. This is an end-of-interrupt
(EOI) observation. A new timer may already be pending. There is no
claim about which individual timer occurrence the guest processed.
Each new export resets the hint to zero before evaluating the cut.

The optional host reads that word from the existing local source RAM
file on eligible retries. It checks the stopped generation, polls at
1 ms intervals and stops on observation or a 150 ms elapsed threshold
with a secondary cap of 160 reads. Host scheduling may extend elapsed
time. Invalid generations cancel the attempt. Either normal outcome
still requires resuspension, a new empty list, unasserted timer,
eligible EL0 state and the full device, FP, memory and ownership checks.
The last refusal resumes and cancels without waiting. Block refusals
use their existing handling. No new mapping, network capability or
checkpoint format is needed.

Worker events record source-irq, timer-wait and fp-retry. Replay
requires matching generation, outcome and elapsed times between
resume acknowledgment and the next request. A zero EOI count can
mean first-attempt success. Check attempts and timeouts separately.

### Console interrupt coalescing

Run `make test-x86-console-host`, `make test-host` and `make gate` and
the two loaded schedules above. The focused host test uses the host
GPA translator and a controlled in-flight predicate. The AArch64
MMIO test separately exercises the actual ACK callback. Only the
QEMU runs exercise the seL4 VMM and guest together.

The console backend sets the queue cause before testing whether the
MMIO interrupt is already in a list register. The existing Arm callback
checks the device status again after slot release. If a completion
arrives between device ACK and GIC EOI, the level remains asserted
and the callback requests another interrupt. With no predicate,
including PCI, the previous injection behavior remains. Neither
path deletes an existing interrupt or edits the GIC shadow.

In the private v7 source, diagnostic word 508 carries a saturating
count of coalesced RX and TX completion batches for this console.
Read console_coalesced from source-irq events. Count a final value
once per source, never once per retry. The count excludes empty
pumps. It records suppression of redundant injections and cannot
prove delivery of individual IRQs. The counter is local to the
device instance and stays outside the 505-word export.

### Guest clock under supervised timer pressure

Use the [v7 maintenance setup](#v7-timer-maintenance) with Linux
AArch64 Buildroot, the file reader, preboot, NBD and retained TCP.
Enable both workloads explicitly. From the repository root with
the SDK and NBD development environment set, run

```sh
export TMPDIR=/var/tmp AOS_RECOVERY_SCAN=file AOS_RECEIVER_PERIOD=seven-vmm
export AOS_RECEIVER_IPC=1 AOS_RECOVERY_PIPELINE=1 AOS_RECOVERY_TIMER=250us-clock
export AOS_RECOVERY_IRQ=eoi
timeout -k 30 2520 make qualification-recovery-integrity
```

Repeat in a second independent checkout. Record the two printed
absolute parent paths as first and second. Preserve their sibling
supervisor directories with worker and console files. Run

```sh
RECOVERY_RUNS="$first $second" make qualification-check-recovery-deadline
AOS_INTEGRITY_CASE=direct AOS_RECOVERY_FIN=drop-ack timeout -k 30 540 make qualification-recovery-integrity
```

The FP program samples Linux CLOCK_MONOTONIC while a separate process
requests 250 µs sleeps. The source publishes the first 256 samples
before pre-copy. The original process drains another 256 samples
after the signal on the receiver. The supervisor retains the original
console record across worker loss. The host checks both copies and
the final console against phase-ordered events. Failed import cases
must have an initial snapshot and no completed sample. Replay refuses
to pool the new profile with timer-only runs. Keep the single dropped
ACK trial separate from the two full matrices.

The largest sample gap includes guest scheduling and local emulator
effects over the entire measurement interval. The probe can miss
changes between reads. Neither this gap nor the host application
interval directly measures suspension time. See the
[observations](dec21/recovery-clock/README.md).

For the separate pacing experiment use AOS_RECOVERY_TIMER=250us-paced
in place of 250us-clock throughout both matrices. Leave all other
variables and limits unchanged. This increases the assembly loop
between clock_gettime calls from 8192 to 65536 iterations. It changes
the number of observations, with coarser coverage between samples.
The separate sleep worker still requests 250 µs. No wall-time spacing
is inferred from instruction counts. The trial and replay include
delay_loops=65536 for this profile. Keep failure artifacts even if
a later trial succeeds.

### Supervised recovery with a 16 MiB page writer

Use the [timer setup](#guest-clock-under-supervised-timer-pressure) in
each checkout with the following settings for both runs.

```sh
export TMPDIR=/var/tmp AOS_RECOVERY_SCAN=file AOS_RECEIVER_PERIOD=seven-vmm
export AOS_RECEIVER_IPC=1 AOS_RECOVERY_PIPELINE=1 AOS_RECOVERY_IRQ=eoi
export AOS_RECOVERY_TIMER=250us-pages
timeout -k 30 2520 make qualification-recovery-integrity
```

Use the same two-directory deadline replay command above. Keep the
direct-only dirty profile and refresh overrides unset. Each timer
iteration sleeps, checks the previous generation if present, writes
32 bytes per 4 KiB page and publishes a tick. The final scan checks
the last complete generation before exit. The 250 µs value is the
requested sleep duration. Actual iteration times include scheduling
and page work. The separate clock process uses the paced loop.

The running refresh must observe all 4096 unique indices advancing
and copy at most 8192 pages including unrelated changes. The frozen
pass still checks the full RAM image. The tags cover page headers
only and have no role in the copy algorithm. Replay checks the refresh
receipt and rejects pooling across workload profiles.

### Guest priority during supervised recovery

Keep the same [page writer setup](#supervised-recovery-with-a-16-mib-page-writer).
Run one matrix alone at 250us-pages. In two separate checkouts run
the following concurrently with AOS_FP_JOB unset.

```sh
AOS_RECOVERY_TIMER=250us-background timeout -k 30 2520 make qualification-recovery-integrity
```

Repeat the pair with AOS_RECOVERY_TIMER=250us-workers. Replay each
pair separately with qualification-check-recovery-deadline. The
background profile starts just the clock and vector witness at
nice +10. The workers profile also starts the timer and page writer
at nice +10. The harness checks Linux process priority at setup and
after recovery. No changes to scheduling in seL4 or to the application
making the callback are required. Linux nice values provide relative
priority and do not establish a CPU budget.

### Receiver refill experiment

Use the [page writer setup](#supervised-recovery-with-a-16-mib-page-writer)
on a Linux host with schedstat available. Start these commands in two
separate checkouts concurrently. Keep AOS_FP_JOB unset.

```sh
export TMPDIR=/var/tmp AOS_RECOVERY_SCAN=file AOS_RECEIVER_PERIOD=seven-refill
export AOS_RECEIVER_IPC=1 AOS_RECOVERY_PIPELINE=1 AOS_RECOVERY_IRQ=eoi
export AOS_RECOVERY_TIMER=250us-pages AOS_RECEIVER_CPU=1
timeout -k 30 2520 make qualification-recovery-integrity
```

Keep each complete evidence tree including receiver-cpu.json. From
one checkout, using the two printed parent paths, run

```sh
RECOVERY_RUNS="$first $second" make qualification-check-recovery-deadline
```

The receiver uses the seven-vmm service and monitor periods with
extra guest vCPU refill capacity. The guest scheduling context grows
by 896 bytes. The combined increase for the seven services, monitor
and guest is 8064 bytes over the minimum object sizes. These are
object sizes within preallocated resources. They exclude alignment.
The source and default receiver retain the previous guest allocation.

For the host placement control set AOS_RECEIVER_PERIOD=seven-vmm.
On the recorded i9-14900KF only, prefix the two timeout commands with
taskset -c 0,4,8,12 and taskset -c 2,6,10,14 respectively. On other
machines choose disjoint physical cores from lscpu -e=cpu,core,maxmhz.
These masks constrain the process trees. They reserve no cores.

For guest counters use seven-vmm without taskset and run the following
separately from deadline replay.

```sh
AOS_FP_JOB=trace AOS_INTEGRITY_CASE=direct timeout -k 30 540 make qualification-recovery-integrity
AOS_FP_JOB=trace AOS_INTEGRITY_CASE=file timeout -k 30 540 make qualification-recovery-integrity
```

The stock guest shell samples its CPU counters around the same
sha256sum and wget commands. These extra reads can affect timing.
Receiver CPU windows use bracketing host samples and include sampling
margins. The affinity string is an observation at startup. Replay
recomputes the timing deltas and rejects mixed instrumentation.
