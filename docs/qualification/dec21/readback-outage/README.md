# Controller loss, quorum outage and ambiguous activation

[Criteria](../../acceptance.md#lost-quorum-during-post-commit-readback) ·
[Protocol and recovery](../../controller.md#revision-bound-claims) ·
[Trust boundary](../../../TCB.md#activation-after-controller-replacement)

## What was exercised

A surviving Linux supervisor controlled two AArch64 QEMU virt boards,
the Buildroot guest, independent volumes, a private network and a
three-voter mTLS etcd cluster. Each trial had separate processes and
storage. After the startup leader fault, stopping the other live voter
leaves a minority. Decision workers had the lab controller identity.
The guest received no migration agent. These are local experiments with
a restricted execution path. A compromised supervisor, loss of the
physical host and general unmodified guest compatibility remain outside
the evidence.

|Receipt|Observation|
|---|---|
|[outage](outage.json)|Initial three failed read attempts followed by one winner and 15 acknowledged records. This build predates revision-bound claims.|
|[rejoin](rejoin.json)|The revised claim path rejected stale and unpinned requests. One winner resumed the guest.|
|[outage2](outage2.json)|21.295 s voter pause including refusal checks, 24.451 s to dispatch, 27.674 s to the awake marker. 15 records acknowledged and no HTTP retry observed.|
|[race](race.json) and [restart](restart.json)|Controller killed before and after commitment. One of two replacements won each race and 14 records were acknowledged in each trial.|
|[timeout](timeout.json)|A real activation attempt timed out with no reply. Its PID owned the durable claim at revision 8. No dispatch, no network connection, no running writer.|
|[loss](loss.json)|The worker died after acquiring a claim. Rollback and duplicate refused. No execution permit reached the supervisor.|
|[vacant](vacant.json)|Rewriting only owner, cooldown or audit at revision 8 with unchanged value and lease invalidated a claim pinned to revision 7. An empty slot was retired once and refused a late claimant. No guests in these four independent stores.|
|[disk](disk.json)|The damaged committed disk was rejected after a lost claim. Source records remained at four with zero running writers.|

The final readback-outage run observed 308 seconds of lease life after
the pause. Ownership and absence of a claim were observed at revision
7 before the claim at 8. The maximum observed disk visibility gap was
25.497 seconds in outage2 and 4.810 seconds in race. These are bounds
between visible records. The outage is guest-visible and fails a
five-second service objective. Dispatch and awake times are separate
observations from the transfer start. Neither measures uninterrupted
execution. No handoff to a second physical machine occurred.

## Preserved failure

The first revision-bound [lost-permit run](permit.json) failed.
It sent a real claim during a minority, observed a timeout, then
expected the next claimant to receive a permit and die by SIGKILL.
That worker [returned false](permit-reply.json) and survived. The
first run did not collect a claim readback, so its cause is uncertain.
The separate timeout run correlated the minority PID with the stored
claim. The deterministic loss trial now keeps the minority probe
separate from the claim that must die. The timeout path conditionally
retires a vacant key and verifies either durable outcome. Neither
path treats a timeout as permission to launch a second writer.

## Reproduction and evidence

Prepare a Linux lab per the [runbook](../../runbook.md). Use separate
checkouts for concurrent trials. Run sequentially in one prepared tree.

```sh
proof=docs/qualification/dec21/readback-outage
sha256sum --strict -c "$proof/tested.sha256" "$proof/../planned-check/fixtures.sha256" "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
make test-host policy-check
make qualification-desktop-write
export TMPDIR=/var/tmp
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
timeout -k 15 405 make qualification-cluster-readback
timeout -k 15 405 make qualification-cluster-claim-revision
timeout -k 15 405 make qualification-checkpoint-controller-restart
timeout -k 15 405 make qualification-checkpoint-controller-loss
timeout -k 15 405 make qualification-checkpoint-readback-outage
timeout -k 15 405 make qualification-checkpoint-claim-timeout
timeout -k 15 405 make qualification-checkpoint-disk-uncertain AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
```

The last lines of versions.txt identify the source parent and cached
NVMe checkout. The tested manifest identifies the overlay on that
checkout. Earlier overlays substitute the hashes in the corresponding
delta. The source field identifies the overlay for each receipt.
The guarded overlay differs from tested only by the vacant-slot test.
The check summaries include the separately executed ignored write
test. No generic OS gate was rerun for these host harness changes.
The receipts omit launch commands, credentials, network payloads
and unrelated events. The cluster and fcluster payload files retain
the snapshot mutation outcomes. The rewrite and frewrite results
predate the fourth store. Command logs and intermediate manifests
remain private under _build/evidence/readback-outage-Mh4WXt.
