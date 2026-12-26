# Receiver process loss, 21 December 2026

[Acceptance](../../acceptance.md#receiver-process-loss-after-import)
and [commands](../../receiver.md#receiver-loss-after-import).
Each replacement trial booted three QEMU virt-10.2 Cortex-A57 boards
in succession on one Linux host. At most two were live together. A
512 MiB Buildroot guest on the v7 seL4 diagnostic path moved with the
direct clock and background-plain workload. Local etcd, private NBD
and the controller remained available. Host workload varied during
concurrent trials and a separate soak.

The first two lines in versions.txt identify the parent revision and
the local NVMe build base. Apply tested.sha256 as the final overlay.
Other manifests list substitutions relative to that set. Host tests
also included ../drain-clock/fixtures.sha256.

|Overlay|Runs and changes|
|---|---|
|run|live1 through live3, ram and disk|
|check and replay|Intermediate checker tests|
|final|An intermediate checker put the profile tracking state in the wrong function. Compilation failed before trials|
|fixed|Corrected replay and explicit frozen source path for revocation. Ordinary and replacement reruns|
|tested|Additional provider ordering and identity unit test and final host checks|

The first three replacements delivered an application callback but
failed after final disk readback. During revocation the new provider
looked for source.raw under its own parent directory. These failed
runs have no guest success receipt. The ram and disk trials changed
one byte on separate private inputs and were refused before replacement
under the staged owner. Neither issued a writer grant or dispatch.

Reduced receipts keep ordered controller events including provider
exits, NBD probe identities and transfer state. They omit command lines,
raw relay and RX captures, and local scratch paths. These are trusted
observations and cannot prove honesty of the local controller.

```sh
proof=docs/qualification/dec21/receiver-loss
sha256sum -c "$proof/tested.sha256"
sha256sum -c "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
timeout 240 make test-host policy-check
make qualification-desktop-write
```

Replay the three corrected replacements separately from the ordinary
transfer. The application deadline returns nonzero. Inspect functional,
retry_coverage, ownership_replayed and all_callbacks_under_limit.

```sh
FP_RUNS="$(echo "$proof"/replaced/checkpoint-*)" make qualification-check-fp-series
```

The checker rejected nine controls. They omitted either provider exit,
changed the failed receiver's denied-write PID, substituted the retired
provider after commitment, repeated the replacement event, omitted the
second fence transaction, changed the failed receiver's cut, substituted
the old writer PID or mixed in an earlier ordinary comparison. The
ordinary directory contains a separate single regression run. It cannot
establish a series deadline.
