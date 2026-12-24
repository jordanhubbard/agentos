# Live ARM receiver loss and cold recovery (#491)

On one Linux host with QEMU 10.2.1 TCG, ARM virt-10.2, Cortex-A57,
Buildroot and three local etcd 3.5.16 voters, the controller kept control
of both QEMU processes and both storage providers. This is the
[planned v7 workload](../../dec21/live-migration/README.md) with
seven-net20 scheduling, a 64 MiB raw volume, timer and dirty RAM work,
persistent records and an open network session.

## Ownership boundary

[Import](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
requires the source to be reaped and the receiver paused with private
networking before injection. After the target-2 commit, before any write
grant, the controller kills and waits for that receiver, stops its
provider, rejects stale rollback and checks both full disk digests.
It verifies the source journal, copies the receiver disk to a fresh
inode, syncs and checks the copy and both originals again.

The [quorum transaction](restart/txn-18.in) compares target ownership,
the staged audit entry, the versioned NBD source fence and storage
fence for the same cut, and absence of grant, retirement, activation,
target fence and recovery audit. It atomically advances ownership,
records the disk hash and writes the audit entry. A wrong cut and
a repeated claim both fail. These predicates supplement the live
controller's process evidence. Missing dispatch alone cannot authorize
a restart. This path requires a surviving trusted supervisor, local
storage and quorum. It cannot fence a remote machine.

The replacement uses the pinned source boot files, fresh RAM, a new
network and the private copy. It checks the journal prefix inside
the guest, writes an instance marker, syncs and pings the gateway.
After shutdown the host compares the complete expected volume with
the new disk and verifies both originals before releasing epoch 3.
The old TCP session, volatile memory and process identity are lost.

## Observations

* [Cold restart](restart/result.json) reached service in 30.020 s
  against a 120 s limit. The interval starts just after commit and
  includes termination and admission. The guest [checked all 13
  records](restart/cold-readback.console) and [received three ping
  replies](restart/recovered.console). [Events](restart/events.jsonl)
  show one successful admission and one successful release.
* [Disk damage](damage/result.json) flipped the last byte of the
  disposable receiver volume after both writers stopped. The
  [copy check](damage/events.jsonl) rejected it before admission.
* [Post-intent loss](intent/events.jsonl) reached a write grant and
  recorded dispatch intent, then killed the destination. Even with
  identical disk hashes, [takeover](intent/txn-20.in) failed. The
  test retained target-2 and left zero writers.
* The [planned control](planned/result.json) transferred in 22.003315 s
  from live-start to application-receipt, with a stop interval bounded
  by 3.215969–3.426531 s and application delay 4.595022 s. It
  acknowledged 32 records and reported no HTTP retry. This single
  regression does not establish a new timing series.

## Reproduce

Use the [receiver setup](../../receiver.md#planned-parallel-validation)
including nbdkit headers, libnbd, etcd, QEMU and the SDK. Use the
December 23 guest-disk qualification lockfile. Start without other
AOS overrides and run sequentially in an isolated local checkout.

```sh
export TMPDIR=/var/tmp AOS_LIVE_PERIOD=seven-net20
AOS_LIVE_FAULT=cold timeout -k 15 600 make qualification-live-migration
AOS_LIVE_FAULT=loss timeout -k 15 600 make qualification-live-migration
timeout -k 15 600 make qualification-live-migration
# Expect make exit 2 with "corrupt recovery stage or changed origin".
AOS_LIVE_FAULT=cold-damage timeout -k 15 600 make qualification-live-migration
cargo test --offline --locked -p xtask --test live_migration
cargo test --offline --locked -p xtask
make test-host policy-check
```

The four trials used [the same changed Rust sources](restart/src.sha256)
over the pressure work. Event excerpts retain phases, transactions and
boot hashes. Planned events replace local home and scratch prefixes.
Console line endings were normalized. [Host results](host.txt) include
12 migration replays and 389 main tests with one ignored.

An initial build lacked nbdkit-plugin.h until the local storage package
include and library paths were set. The [first run](fence/result.json)
compared an unprefixed source fence and stopped with target-2 retained.
The [next run](boot/result.json) admitted epoch 3 but could not launch
because the fresh board inherited file-backed source RAM settings.
A dedicated cold boot role now leaves migration backing disabled.
[Earlier corruption](damage-early/result.json) was also refused. All
completed guardian reports record removed scratch and zero children.
