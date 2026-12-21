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
