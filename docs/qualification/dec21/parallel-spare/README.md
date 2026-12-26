# Concurrent spare staging and readback, 21 December 2026

[Criteria](../../acceptance.md#parallel-staging-and-verification-on-the-reserved-receiver)
and [launch](../../receiver.md#parallel-spare-transfer). One Linux host
ran five overlapping trials and a separate soak. Each trial used three
2048 MiB QEMU virt-10.2 Cortex-A57 boards, local etcd and isolated
volume services. The v7 Buildroot diagnostic guest had 512 MiB RAM.
The controller kept the original peer and the frozen disk and RAM.
Host scheduling and guest progress varied across trials.

Versions.txt begins with the source parent and NVMe scratch base.
The tested overlay identifies host checks and replay. The run manifest
lists only differences for the QEMU executions. The replay checker
changed after launch. The staged worker and QMP code remained the same.
Controller receipts omit launch paths, packet and ring samples and raw
serial. Retain the full private runs for debugging. These records
assume the local controller reported events honestly.

```sh
proof=docs/qualification/dec21/parallel-spare
sha256sum -c "$proof/tested.sha256"
sha256sum -c "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
timeout 240 make test-host policy-check
make qualification-desktop-write
FP_RUNS="$(echo "$proof"/parallel/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/serial/checkpoint-* "$proof"/../reserved-receiver/ready/checkpoint-*)" make qualification-check-fp-series
```

|Instance|Cut attempts|Staging overlap ≥ ms|Scan overlap ≥ ms|Application gap ms|
|---|---:|---:|---:|---:|
|18f359b5e3782850|6|72.508|309.669|7575.082|
|18f359b6090a2fbc|2|62.426|311.062|6803.134|
|18f359b6227cbc9e|9|71.765|302.098|8876.942|
|Serial control|3|—|—|7401.323|

Both series commands return nonzero for the application deadline.
All four transfers retained connection continuity and replayed ownership.
The damage run changed one byte of spare RAM. The two reads agreed
on a digest different from the source. The provider denied a write
by the damaged spare and the controller reaped it with staged ownership.
No writer grant or dispatch followed. All five cleanups removed scratch
and reported zero remaining children.

The eight checker controls omitted or duplicated staging, removed disk
duration, changed the stage PID, removed the combined read duration,
eliminated overlap in either phase or mixed in a serial trial. Both
read timing mutations also changed the matching result receipt.
