# VMM block drain trials, 21 December 2026

[Acceptance](../../acceptance.md#vmm-block-drain-hint-during-direct-clock-migration)
and [commands](../../receiver.md#vmm-block-drain-observations).
Each trial used a pair of QEMU virt-10.2 Cortex-A57 machines, seL4,
a 512 MiB Buildroot guest, the v7 diagnostic VMM, private file-backed
source RAM and local storage and quorum services. All ran on one
Linux host alongside a separate soak. This is a guest handoff between
independently booted systems. The local controller and private scratch
files are trusted. This does not test physical fencing or cross-ISA
migration. No guest or host clock was accelerated for these trials.

The first two lines of versions.txt identify the parent checkout and
local NVMe build base. checker.sha256 contains the final overlay on
that base. Other manifests give substitutions relative to checker.sha256.
For gate and run omit xtask/src/qualification/drain.rs as well.
All overlays use the same target C except the two explicit mutations.
For fault reproduction apply one patch at a time with patch -p1 in
a disposable tree and force a fresh source build.

|Overlay|Evidence|
|---|---|
|gate|OS gate and split control on the updated VMM|
|run|Three concurrent release trials in live and live1 plus permanent cancel|
|serial|Three successive releases in one tree and initial unarmed fault in another|
|initial|First corrected polling time accounting. Old split cancellation replay failed on attempt eleven|
|replay|Fixed split delay lookup, series and cancellation mutations, silent signal|
|checker|Explicit rollback on invalid generation, abort and persistent faults, recheck, confirm and host tests|

The serial releases overlapped independent jobs on the host. They do
not constitute an idle-host benchmark. Successful and failed trials are
retained. The reduced event and result files omit command lines, paths,
raw relay traffic and large receiver snapshots. They support replay of
recorded protocol observations and cannot authenticate host behavior.
The media check used the [existing kit](../arm-turnover/README.md)
and the archive, boot-kit and offline input SHA-256 lists.

The unarmed patch forces zero on the initial busy probe. The original
trial stopped after source resume with guardian cleanup. The silent patch
suppresses publication of the even generation. The guest kept running
while the controller waited 1,501,495 µs. A fresh preflight then refused
six more CPU samples before admitting attempt eight. The callback took
7,606,404 µs. This trial is excluded from unmodified VMM timing.

The cancellation mutations in checks.txt changed the second initial
generation to one, shortened the interval to 199999 µs, asserted a
completion despite the hold, removed the poll or set 801 reads. Series
controls mixed policies, regressed the first observed generation to zero,
removed the first sample or shifted its end 20 seconds forward.

The fixed unarmed cases both failed intentionally with the original
generation error after cancellation. The released hold produced 18
verified records and guest uptime advanced from 48.49 to 69.23 seconds.
The persistent hold produced 15 and advanced from 49.14 to 66.62.
In both histories transaction seven cancelled the standby, eight denied
the stale target and nine released the reservation after storage teardown.
The permanent unmodified hold also replayed successfully twice.

For the final host tests add fixtures.sha256 to the checker overlay.
The new Linux integration tests use the real replay executable with the
original split and drain records. Reproduce from the repository root.

```sh
proof=docs/qualification/dec21/drain-clock
sha256sum -c "$proof/checker.sha256"
sha256sum -c "$proof/fixtures.sha256"
cargo test --offline -p xtask
timeout 240 make test-host policy-check
make qualification-desktop-write
timeout -k 20 1800 make gate QEMU_TEST_TIMEOUT=300
make qualification-check-fp-cancel FP_CANCEL_RUN="$proof/cancel"
make qualification-check-fp-cancel FP_CANCEL_RUN="$proof/recheck"
make qualification-check-fp-cancel FP_CANCEL_RUN="$proof/../split-clock/cancel"
```

The following comparisons intentionally retain timing failures. Run each
separately. The split comparison includes three archived controls.
The failure-injection comparison combines silent and the two concurrent
successes solely to replay the timeout case. It supplies no timing claim
about the unmodified source.

```sh
FP_RUNS="$(echo "$proof"/control/checkpoint-* "$proof"/../split-clock/release/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/silent/checkpoint-* "$proof"/live/checkpoint-*)" make qualification-check-fp-series
```

Replay the three consecutive releases separately.

```sh
FP_RUNS="$(echo "$proof"/serial/checkpoint-*)" make qualification-check-fp-series
```

Each had one busy refusal. Polling took 931656 to 941059 µs while the
source ran. Final stop bounds across the three trials span 2838632 to
3267609 µs. These are bounds derived from control calls. They exclude
earlier rejected pauses and differ from application callback latency.
The concurrent live1 trial exhausted its budget after two poll timeouts,
a completion and nine CPU refusals with occupied interrupt slots. Its
receipt records a failed migration. The event history includes source
verification, cancellation and storage revocation. It has no callback.

The all group combines only successful, unmodified drain transfers,
including the repeat after the controller error handling fix. The
groups in timing.jsonl overlap. Never add their trial counts.

```sh
FP_RUNS="$(echo "$proof"/live/checkpoint-* "$proof"/serial/checkpoint-* "$proof"/confirm/checkpoint-*)" make qualification-check-fp-series
```

All four series reported functional and retry coverage with every
ownership history replayed. All four returned failure on the callback
deadline. This does not establish a latency improvement. The additional
failed live1 attempt must count in availability assessments.
