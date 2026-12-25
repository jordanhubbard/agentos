# Delegated writer and activation history

[Issue 510](https://github.com/jordanhubbard/agentos/issues/510) ·
[Acceptance](criteria.txt) · [Local controller tests](../dispatch-rewrite/README.md)

## Why the controller checks a publication count

A decision is meant to be published once. A second put with the same
receiver PID and migration cut passed a comparison of values alone.
[Local dispatch](../dispatch-rewrite/README.md) demonstrated this with
real voters. The same comparison appeared in delegated placement and
controller-loss handling. A successful read of the expected value could
therefore authorize progress despite an inconsistent decision history.

The [observer](../../../../xtask/src/qualification/quorum/supervisor/linux/storage.rs)
now compares the version and value together in each consuming transaction.
[Placement](../../../../xtask/src/qualification/quorum/supervisor/linux/storage/placement.rs)
checks the initial writer before confirming status. [Replacement decisions](../../../../xtask/src/qualification/quorum/supervisor/linux/storage/decisions.rs)
check the writer before activation and require a single publication
on readback of either decision. [Retirement](../../../../xtask/src/qualification/quorum/supervisor/linux/storage/dual.rs)
checks the first writer throughout replacement and separately checks
the second writer and activation when present. Absent keys must remain
at version zero. The initial quorum read selects a branch. The consuming
transaction rechecks the decision atomically with its other conditions.

This assumes the voter data and administrative identity remain trusted.
Keys must be retained. Deletion followed by recreation can reset a key's
version. The check does not establish physical fencing, prevent a
privileged operator rewriting the store, or allow a second dispatch
when prior activation is uncertain. A refused retirement leaves the
instance fenced for investigation.

## Private Arm scenarios

Run one scenario at a time using the [Linux supervisor setup](../../volume.md#sequential-arm-process-failures).
Use dedicated scratch space, QEMU 10.2.1 Arm virt TCG, Buildroot, the
release SDK and the private etcd, NBD and process isolation tools.
Start without AOS overrides. Each run uses fresh instances. The
[manifest](source.gz) records Git blob IDs in the private build tree.
The Cargo.lock digest matches the [local trials](../dispatch-rewrite/README.md).

```bash
export TMPDIR=/var/tmp
for mode in dual-rewrite dual-writer dual-activation-reply dual-intent intent; do
    timeout -k 15 600 taskset -c 12-23 make qualification-fp-recovery AOS_FP_RECOVER="$mode"
done
cargo test --locked --offline -p xtask --test delegated_grants
make test-host
cargo test --locked --offline -p xtask
```

The observer takes custody of the source and target after the initial
controller dies. In the dual cases it supervises a replacement controller
and fences the replacement after that controller dies too. A successful
retirement of the already stopped second writer preserves its committed
owner. It grants no restart authority.

[Rewrite](dual-rewrite/result.json) uses the dual-writer kill point.
It injects the duplicate only after the second reap and storage fence.
The [transactions](dual-rewrite/transactions.json) show txn-35 writing
the identical value under the retirement predicate, txn-36 refusing
retirement with that same predicate and txn-37 confirming version two
with the original owner and absent activation. [Writer control](dual-writer/result.json)
retires the unmodified grant exactly once and denies replay.

[Activation reply interrupted](dual-activation-reply/result.json) killed
the replacement controller after commit and before the reply. The
[confirmed intent](dual-intent/result.json) run reached the activation
status readback and rejected malformed, stale and replayed requests
before controller loss. All four dual runs retained recovered-3 and
showed no journal growth at the second fence. Journal counts before and
after were 8/8 for rewrite, 7/7 for the writer control, 8/8 for lost
activation reply and 7/7 for confirmed intent. The first provider denied
old connections and writes. These results do not imply zero downtime,
live migration success, or recovery of a running guest.

The [Rust replay](../../../../xtask/tests/delegated_grants.rs) consumes
the four dual receipts, compares transaction outcomes to the observer
events, checks PID and cut bindings and counts every guard referencing
the writer or activation value. Each transactions.json preserves the
top-level etcd transaction inputs and outputs by name. Each raw.tar.gz
holds the original logs, including separate worker, custodian and
second-fence evidence where applicable. Inspect their event streams
separately since local transaction numbering can overlap.

The [first controller intent run](intent/result.json) independently
rejected retirement of target-2. [Transaction 6](intent/transactions.json)
confirmed the single writer and activation decision under the owner
and spare slot revisions. There was no replacement dispatch.

All five guardians reported zero remaining children and removed scratch
storage. [make test-host](host.log.gz) passed. The [xtask suite](xtask.log.gz)
passed 509 tests with 10 ignored. The [host source list](host.gz)
adds the replay test to the trial sources.
