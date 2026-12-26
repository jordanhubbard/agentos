# Reserved receiver, 21 December 2026

[Acceptance](../../acceptance.md#reserved-replacement-on-the-direct-v7-path)
and [launch instructions](../../receiver.md#reserved-receiver-after-import).
One Linux host ran private local etcd members, NBD providers and three
QEMU virt-10.2 Cortex-A57 boards with a Buildroot guest on the v7 seL4
diagnostic path. Trials overlapped each other and an independent soak.
The controller retained the network peer, disk and 512 MiB RAM copy.

|Trial|Receiver selection after kill request (ms)|Application gap (ms)|Acknowledged records|
|---|---:|---:|---:|
|18f3596797438cac|521.545|7410.593|23|
|18f3596783021db8|548.371|7517.659|24|
|18f35967b331600f|523.647|7821.441|24|
|Cold control including boot|7440.954|14230.409|24|

The reservation moved spare boot outside the interruption. Each transfer
replayed 16 transactions during interruption and missed the 5000 ms
application deadline. This small concurrent sample cannot establish a
latency bound. Double loss exited nonzero after both provider exits and
two matching fence checks. No commitment, writer or dispatch followed.
The four failed directories retain the original directory collision.
Every trial reported zero children remaining and scratch removal.

The first two versions.txt lines give the repository parent and local
NVMe build base. The tested overlay identifies the final host checks
and replay code. The other hash lists are substitutions relative to it.
Collision covers the failed group and cold control. Run covers the
corrected ready and double groups with an earlier replay checker.
Host checks also used the drain-clock fixtures. Receipts exclude private
commands, raw relay samples, RX and ring data. The controller is trusted.

```sh
proof=docs/qualification/dec21/reserved-receiver
sha256sum -c "$proof/tested.sha256"
sha256sum -c "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
timeout 240 make test-host policy-check
make qualification-desktop-write
FP_RUNS="$(echo "$proof"/ready/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/cold/checkpoint-* "$proof"/../receiver-loss/replaced/checkpoint-*)" make qualification-check-fp-series
```

Both series commands exit nonzero on timing. Inspect timing.jsonl for
functional results. checks.txt records ten rejections with the busy
denial omitted, contention allowed, the switch connected, duplicate
pair, wrong first transfer transaction, reversed provider identities,
mixed cold and warm trials, missing release, invalid fence reservation
or stale release allowed. Two earlier file scan series still passed.
