# Final receiver RAM checks, 21 December 2026

[Acceptance](../../acceptance.md#final-paused-receiver-ram-readback)
and [run commands](../../receiver.md#final-receiver-backing-scan).
The first two lines in versions.txt give the parent and private local
build base. check.sha256 lists the final overlay for the private builds.
The base and run manifests give only substitutions relative to it.
The guest, VMM and seL4 images use the same source for all groups.

|Group|Source overlay and scenario|
|---|---|
|base|base, ordinary QMP final read|
|file|run, direct final read|
|compare|run for the 301353 µs scan and check for the other two. Both reads on one paused machine|
|damage|run, last byte corrupted and mismatch reported|
|reject|check, same corruption with ownership, volume and process checks|
|verify|check, repeat of the file group|

Each transfer used two QEMU virt-10.2 Cortex-A57 machines on one Linux
host, 512 MiB Buildroot, v7 FP and clock workload, direct source backing,
stop-read staging, context retries and background-plain scheduling.
Groups overlapped each other, the separate soak and host tests.
Timing is host-specific. Compare always read the file first. Neither
the ordering nor cache effects were randomized. A faster scan need
not imply a faster application callback.

Each successful trial retains the result fields and ordered events
needed for independent replay, plus the final target RAM timing event.
Large transport logs and local command paths are excluded. The
comparison's target.jsonl measures both scans together. Use scan_us
and qmp_us in the receiver-scan event for individual observations.
The first damage run left cleanup to the guardian. The second
demonstrated staged ownership, rejection of writes and receiver death.
Both commands intentionally failed. Neither is a transfer sample.

The initial scratch tests lacked the preceding Linux CLI integration
fixtures. Final host checks also used ../drain-clock/fixtures.sha256.
Run these commands at the repository root.

```sh
proof=docs/qualification/dec21/receiver-backing
sha256sum -c "$proof/check.sha256"
sha256sum -c "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
timeout 240 make test-host policy-check
make qualification-desktop-write
```

Run each replay separately. A callback of at least 5000000 µs returns
failure even if functional, ownership and retry checks succeed.

```sh
FP_RUNS="$(echo "$proof"/base/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/file/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/compare/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/verify/checkpoint-*)" make qualification-check-fp-series
```

Replay negatives in checks.txt substituted a QMP control, removed or
duplicated the scan event, changed its digest or elapsed microseconds,
or changed the receipt to 255 frames or an undeclared QMP time.
The checker assumes a trusted controller and local evidence files.
