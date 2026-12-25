# Local writer grant history before Arm dispatch

[Issue 509](https://github.com/jordanhubbard/agentos/issues/509) ·
[Criteria](criteria.txt) · [Cancellation boundary](../intent-cancel/README.md)

## Failure and correction

The local [dispatch transaction](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
compared owner, PID, cut, absent retirement and absent activation. An
in-place second put of the same writer value still matched. The
[pre-intent recovery path](../../../../xtask/src/qualification/quorum.rs)
had the same gap. This weakens the single-publication invariant between
controller and storage service. It does not by itself demonstrate two
running writers. Confidence is high for this local scenario.

Require version one of a present destination grant during both checks.
Recheck the source and storage fence values in the same transaction as
dispatch intent. Cancellation retains its existing single grant and
single intent constraints. Missing grants still require version zero.
A rewritten key now leaves the workload fenced for operator investigation.
The transaction cannot establish what a lost controller executed.

This assumes a trusted quorum and controller, exclusive control of the
VMs, administrative interfaces and storage, and no key deletion during
the workload. Version one alone cannot detect deletion and recreation.
An independently protected creation revision would be needed for that
case. This result covers the local path. Delegated replacement admission
and independent hosts require separate qualification.

## End-to-end injection

Two real Arm virt-10.2 Cortex-A57 TCG machines run the Buildroot live
workload. Three etcd voters, the NBD services and private network share
a single Linux host. With the destination paused and a writer granted,
[transaction 18](grant-rewrite/txn-18.in) uses the new dispatch guard
to conditionally rewrite the identical bytes. Then read-only predicates
test what could be admitted. The [old comparison](grant-rewrite/txn-19.in)
[matched](grant-rewrite/txn-19.log). The [new comparison](grant-rewrite/txn-20.in)
[failed](grant-rewrite/txn-20.log). Neither probe publishes activation.

The [events](grant-rewrite/events.jsonl) show a paused receiver with
idle NIC, reap, zero destination writes, [retained connection denial](grant-rewrite/destination-retained.log),
[refused retirement](grant-rewrite/txn-22.log), refusal of the no-grant
takeover and rollback denials. [Result](grant-rewrite/result.json)
retains owner target-2 with no running writers and 14 source records.
The receiver never resumed. No physical machines participated.

## Reproduction

Use the [private receiver setup](../live-cold/README.md#reproduce) and
a dedicated Linux checkout. The [tested files](source.gz) identify
source blob IDs because the private build tree has an older Git index.
Cargo.lock SHA-256 was `3e72225020bd2fd120cff60c33346c06235f991ad26fd3b64d497c6f00e05bb9`.
Clear other AOS overrides and run sequentially.

```bash
export TMPDIR=/var/tmp AOS_LIVE_PERIOD=seven-net20
for fault in grant-rewrite grant-cold intent-cold; do
    AOS_LIVE_FAULT="$fault" timeout -k 15 600 taskset -c 12-23 make qualification-live-migration
done
unset AOS_LIVE_FAULT
timeout -k 15 600 taskset -c 12-23 make qualification-live-migration
make test-host
cargo test --offline --locked -p xtask
```

[Replay](../../../../xtask/tests/live_migration.rs) checks the recorded
transaction guards and results, event order, identity, revocation,
preserved owner and absence of activation. The supporting archives
contain console, serial, build, voter and stderr logs. Transaction inputs
and outputs are separately readable in each run directory.

## Regressions

The [pre-intent retirement](grant-cold/result.json) restored guest
service in 31.800 s with the single grant. [Admission](grant-cold/txn-24.in)
succeeded, then [replay](grant-cold/txn-25.log) failed. After a valid
[dispatch intent](intent-cold/txn-18.in), the surviving controller
[cancelled before first resume](intent-cold/result.json) and recovered
in 36.681 s. [Admission](intent-cold/txn-26.in) succeeded once and
[replay](intent-cold/txn-27.log) failed. These are cold starts.

[Host tests](host.log.gz) passed. [xtask](xtask.log.gz) passed 508
tests with 10 ignored. The [host manifest](host.gz) differs from the
QEMU source list only in the additional live_migration.rs replay checks.
[Delegated checks](https://github.com/jordanhubbard/agentos/issues/510)
are tracked separately.

## Ordinary transfers

The [seven-net20 run](ordinary/result.json) completed the functional
transfer. [Dispatch](ordinary/txn-18.in) committed with version one.
The final stop through dispatch was bounded by 3.746327–4.067614 s.
The application response took 5.620476 s from cut-loop entry, **missing**
the strict five-second limit. The upper bound on the visible write gap
was 5.936 s. The guest reported no clock reversal. The raw command's
pass field is functional. It does not override the callback requirement.

For comparison run the same last live command with
`AOS_LIVE_PERIOD=seven-net20-guest36`. Only the receiver scheduling profile
changes. The extra resource services and held-write configuration of the
[separate fence campaign](../guest-period/README.md) are absent here.
Do not pool these results or count them as a three-transfer campaign.

The [guest36 comparison](guest36/result.json) completed and released
the owner. The stop through dispatch interval was 3.484465–3.638707 s,
the application response took 5.036697 s and the upper bound on the
write gap was 5.568 s. No backwards clock samples were observed.
Both application misses are tracked in [#511](https://github.com/jordanhubbard/agentos/issues/511).
These observations cannot attribute the misses to the transaction change.
