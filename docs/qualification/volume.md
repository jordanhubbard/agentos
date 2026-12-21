# Retain an ARM recovery disk through lab teardown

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
Surviving-quorum reconciliation is tracked in
task_e934bec1c0004356bdb924760ab3a88c.
