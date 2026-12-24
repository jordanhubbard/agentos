# Cold recovery between dispatch intent and first resume

[Issue 506](https://github.com/jordanhubbard/agentos/issues/506) ·
[Criteria](../../acceptance.md#local-controller-cancels-an-unconsumed-dispatch-506) ·
[Before intent](../grant-recovery/README.md)

## Authority boundary

Use the [local live lab](../live-cold/README.md#reproduce). Two Arm
virt-10.2 Cortex-A57 QEMU 10.2.1 TCG machines run the Buildroot v7
qualification path with a 64 MiB raw volume. The three etcd 3.5.16
members, NBD providers, QMP endpoints, isolated network and supervisor
share one trusted Linux host. Only the surviving supervisor has the
child handle and knows it has never sent resume. No other controller
can acquire that fact from the durable log. Loss of this supervisor,
unknown dispatch status or observed receiver execution requires keeping
the frozen copy offline. The protocol relies on exclusive control of QMP,
guest launch and disk files. There is no independent-host fence here.

1. The [import path](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
   commits ownership after source exit. It publishes the destination
   writer and dispatch intent. Before any resume it requires QMP paused
   and an idle NIC, kills and reaps the receiver and revokes storage.
   Retained write, flush, read and reconnect must fail. Require zero
   synced destination writes and stop the provider.
2. Preserve the original grant-only and no-grant refusals. Check the
   whole source and target disks and the guest journal. Stage and sync
   a private copy and [check all digests again](../../../../xtask/src/qualification/handoff/checkpoint.rs).
3. The [quorum transaction](resume-guard/txn-26.in) checks ownership,
   both source fences, the staged audit, exact single grant and intent
   for this PID and cut, no cancellation or retirement, no target fence
   and no prior recovery. One write set adds cancellation, retirement,
   target fence, epoch-3 ownership and audit. Both historical records
   remain. [Quorum logic](../../../../xtask/src/qualification/quorum.rs)
   requires a rejected replay before cold boot.
4. Boot a new guest, verify every sector in the journal, write to the
   recovered volume, check the instance marker and network and release
   ownership after exit. No guest memory, timer state or TCP session is
   recovered. This measures crash recovery separately from live migration.

## Receipts

The [successful recovery](resume-guard/result.json) took 29.856 seconds
from the injected loss window to service proof. [Events](resume-guard/events.jsonl)
and [guest console](resume-guard/recovered.console) bind the original
instance and fresh service. Transactions 20 and 21 refused ordinary
recovery. Transactions 23–25 rejected a mismatched intent, grant and cut.
Transaction 26 succeeded and 27 rejected its replay. Transaction 28
released the recovered workload.

The [disk fault](reject-damage/result.json) stopped with
`corrupt recovery stage or changed origin` before recovery admission.
Both guardians reported zero remaining children. The original cancel
and damage compile logs record a Rust borrow error before either lab
launched. Computing the negative guards before the transaction fixed it.

## Reproduce

Use a private local checkout with the release 0.8.0 SDK and no other AOS
overrides. Each invocation gets fresh QEMU processes and storage. Allow a
600 s outer timeout with a 15 s kill grace per scenario. Run separately.

    export TMPDIR=/var/tmp AOS_LIVE_PERIOD=seven-net20
    AOS_LIVE_FAULT=intent-cold make qualification-live-migration
    AOS_LIVE_FAULT=intent-damage make qualification-live-migration
    AOS_LIVE_FAULT=grant-cold make qualification-live-migration
    AOS_LIVE_FAULT=loss make qualification-live-migration
    make qualification-live-migration
    cargo test --locked --offline -p xtask --test live_migration
    cargo test --locked --offline -p xtask
    make test-host
    make gate QEMU_TEST_TIMEOUT=300

Expect a nonzero result for intent-damage. Inspect the exact reason and
guardian cleanup. The [replay test](../../../../xtask/tests/live_migration.rs)
uses both positive and negative archives. The source manifests list Git
object IDs and paths from each build tree. The two original scenario
inputs preceded only the new archive assertions in live_migration.rs.

The [pre-intent regression](original/result.json) restored service in
30.136 seconds. The [ordinary loss test](refusal/result.json) kept target-2
as owner with zero running writers and refused cold restart. Running
`AOS_LIVE_PERIOD=seven-refill AOS_LIVE_FAULT=intent-cold make qualification-live-migration`
[failed admission](wrong-period/result.json) before starting a guest.
All 15 live-migration tests passed. The full offline Rust suite reported
477 passes and 10 ignored. The host suite exited zero.

[Planned transfer](planned/result.json) passed on the same workload.
The final stop through dispatch was bounded by 2.570–2.696 s. The
application receipt arrived at 3.640 s from cut-loop entry. The
guest journal reached 33 acknowledged records from 12 on the source.
The observed disk visibility gap was 4.311–4.322 s. These are single-run
observations on a shared test host. The separate cold recovery read
back all 12 original sectors and used a fresh network.

The [combined OS gate](gate.log.gz) exited zero with 47 board checks.
The optional RemoteOS SDL binary was unavailable. The [gate manifest](gate.gz)
matches the staged 1,885 source and build paths and the host check inputs.
