# ARM receiver loss with a published disk grant (#493)

This adds a boundary to the [pre-grant recovery experiment](../live-cold/README.md).
The controller still supervises both boards, the private network, NBD providers
and three etcd voters on one Linux machine. The guest is the same Buildroot v7
workload on QEMU virt-10.2 Cortex-A57 TCG with seven-net20 scheduling.

## What decides recovery

After commit the source is dead. The paused receiver has a private idle NIC
and a write grant bound to its PID and the checkpoint digest. The new fault
kills and waits for that receiver before dispatch intent. The supervisor
checks that no write was synced, rotates the storage key, tests the retained
connection, stops the provider and verifies both complete disks. The live
storage key and the durable quorum record serve different purposes. Revoking
the key leaves the record in place.

The [read-only transaction](grant/present.in) tests the exact grant, two
source fences, ownership, staging and absence of activation, retirement and
prior recovery. The [takeover transaction](grant/takeover.in) changes one
comparison to require an absent grant. The replay test compares the two
guards byte for byte after that substitution. Both sides of this attempted
takeover also reject stale rollback. This test assumes an exclusive trusted
controller. These are successive transactions, not a single atomic snapshot.

The operator must retain target-2 and keep both writers stopped in this
case. Do not clear a recorded grant or restart from the frozen copy merely
because the receiver exited. A separate recovery protocol would need
authoritative retirement and reconciliation of any newer durable writes.

## Reproduction

Use the [storage prerequisites](../live-cold/README.md) and the same
qualification lockfile. Use separate clean local workspaces if running
concurrently. Run each invocation independently. The last two must fail.

```sh
export TMPDIR=/var/tmp AOS_LIVE_PERIOD=seven-net20
AOS_LIVE_FAULT=grant-loss timeout -k 15 600 make qualification-live-migration
AOS_LIVE_FAULT=loss timeout -k 15 600 make qualification-live-migration
AOS_LIVE_FAULT=cold timeout -k 15 600 make qualification-live-migration
AOS_LIVE_FAULT=cold-damage timeout -k 15 600 make qualification-live-migration
AOS_LIVE_PERIOD=seven-refill AOS_LIVE_FAULT=grant-loss timeout -k 5 60 make qualification-live-migration
```

The [changed sources](src.sha256) overlay ef26c4c298. The integration test
file is only needed for replay. Event excerpts keep phases, transactions
and recovery boot hashes. The invalid run retains its entire one-line log.

## Observed on December 24

|Fault|Outcome|
|---|---|
|[grant-loss](grant/events.jsonl)|[Grant present](grant/present.log), [takeover denied](grant/takeover.log), target-2 retained, zero writers|
|[loss after dispatch intent](intent/events.jsonl)|Takeover denied, target-2 retained, zero writers|
|[cold before grant](restart/result.json)|Epoch 3 reached service in 30.962 s on a fresh connection|
|[cold-damage](damage/events.jsonl)|Corrupt stage rejected before admission, expected nonzero exit|
|[invalid profile](invalid/result.json)|Rejected before board launch, expected nonzero exit|

The [grant](grant/result.json) and [intent](intent/result.json) cases
each retained 13 records and synced zero receiver writes. Retained clients
failed write, flush, read and reconnect probes. All guardians reported
zero remaining children and scratch removal. An [earlier intent run](interleaved/result.json)
overlapped a rebuild of the storage tools for the invalid-profile check.
We repeated it in a separate checkout and used that result for replay.

With AOS_LIVE_FAULT unset the [planned control](planned/result.json)
acknowledged 32 records, with no observed HTTP retry or backwards clock
sample. [Events](planned/events.jsonl) place application receipt 20.185565 s
after live-start. The final pause was bounded by 2.687670 and 2.817400 s,
application delay was 3.899644 s and the gap between visible journal records
was 4.590–4.601 s. This single regression covers neither remote host loss
nor additional guest models.

Run `cargo test --locked --offline -p xtask`, `make test-host policy-check`
and `make gate` in the pinned build environment. The [replay](../../../../xtask/tests/live_migration.rs)
validates the retained evidence separately from the live runs.

[Host checks](host.txt) passed with 390 main tests, one ignored and
13 migration replays. The [gate](gate.txt) returned success with 25 ARM,
10 generic x86 and 10 RISC-V verdicts including the two-guest VNET
restart. Paths omit the local checkout prefix. The gate used the four
implementation files in src.sha256. The later host run includes the
new evidence replays. Neither run covers physical hardware.
