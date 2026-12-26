# Arm admission after a full voter outage

[Issue 447](https://github.com/jordanhubbard/agentos/issues/447) ·
[Acceptance](../../acceptance.md#arm-grant-reconciliation) ·
[Runbook](../../runbook.md#recovering-arm-grants-before-dispatch)

## Decision and scope

Use separate atomic transactions for issuance and dispatch.
[Slot](../../../../xtask/src/qualification/quorum/membership/worker.rs)
records a grant conditioned on the Arm proposal, slot predecessor and
absence of a cancellation or prior issuance. A second transaction
requires the current grant and an absent dispatch record. Only the
client receiving a successful claim can construct a permit. Retirement
also requires that claim. This costs an additional quorum round trip.
A lost claim reply can strand the slot. Retrying a possibly delivered
UART request would risk duplicate execution.

    Arm proposal → issue grant → claim dispatch → UART START → retirement
                         ↓             ↓
                 recover if unused    withhold on ambiguous delivery

All trials run on one Linux host using the [existing Arm board and
identities](../arm-authority/README.md). QEMU, the operator and the
management connection survive the outage. After stopping the first
worker, the operator checks the frozen counters across each restart.
Three original etcd processes are killed and reaped. Replacements
reopen their data, elect a leader in a higher term and retain all
endpoint, member and cluster identities. The harness probes mTLS and
checks that the Arm principal cannot alter state, issuance,
cancellation or dispatch records. It trusts the local controller.
This is a disposable store with one board lifetime. No physical host
failure, reboot of the board, live guest move or remote fence is proven.

| Trial | What is interrupted | Required behavior |
|---|---|---|
| discard | Successful issuance client exits, reply discarded unread | Claim the existing grant once |
| timeout | Two voters lost before issuing | Resolve committed or pending from quorum |
| pending | Proposal stored, request prepared but unsent | Cancel, reject delayed request, require fresh proposal |
| claimed | Successful dispatch client exits, reply discarded unread | Confirm durable claim, withhold START, leave reservation |

Reconciliation accepts no fault-type argument. It tries to cancel an
unissued proposal atomically. A cancellation marker blocks the original
request even if the Arm role restores the old proposal. A new retry
proposal can then be authorized. If cancellation fails, dispatch still
requires affirmative proof of issuance. Refusal to dispatch must be
explained by a matching durable claim or the scenario fails. Each branch
also tests duplicate issuance and duplicate dispatch.

## Failures that changed the test

The [first failure](race.json) showed an active second worker in the
[START reply](race-frames.jsonl). Its [serial fault](race-serial.txt)
followed later. The [operator](../../../../xtask/src/qualification/arm/port.rs)
now accepts that intermediate state, checks monotone bounded counters
and polls STATUS up to eight times. It requires exact final fault counts.
A [separate stale scratch build](stale-overlay.txt) lacked the cleanup
API update. The [tested overlay](recovered.sha256) includes the entire
qualification source tree and precedes the narrative updates.

An [incorrect assertion](late.json) equated a [timeout](late.txt) with
absence of a durable grant. The [actual recovery](late.jsonl) refused
cancellation and accepted the first claim after restart. The test now
uses the durable outcome for this case. A separate pending case forces
the cancellation path without guessing the fate of a timed-out write.

## Observed recovery

[Four complete runs](runs.jsonl) used the pinned direct image under
QEMU virt TCG with a single Cortex-A57 and 2 GiB, plus three local
etcd 3.5.16 processes per case. All sixteen restarted stores passed.
The interval from reaping the last voter to confirming membership,
TLS and role denials was 535524–1311842 µs. This excludes the timeout,
the reconciliation transactions and dispatch. It measures a local
test environment. There was no migration.

Each run started the successor once in [discard](discard.jsonl),
[timeout](timeout.jsonl) and [pending](pending.jsonl). Three timeout
trials resolved to pending. [The fourth](timeout-committed.jsonl)
recovered a committed grant after the same terminal timeout. The delayed request input compared byte for
byte with the rejected submission in each pending trial. There was no
second start in [claimed](claimed.jsonl). All 96 attempts to write or
delete controller records as the Arm principal were denied.

The fourth counted run DYRKwl matched the tested code with updated
runbook prose. Another repeat WW6MI9 ran an earlier three-case build
after the scratch copy stopped on a documentation mismatch. It passed
but is excluded from the totals. The ordinary Arm admission suite
tNJ5rC passed and reproduced all seven original artifact digests.
Guarded authority, cleanup injection, 351 default xtask tests, the
separately selected SATA test, host tests and policy checks passed.
This change is confined to the host harness and documentation.
