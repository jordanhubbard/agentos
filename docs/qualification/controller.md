# Replacing the ownership controller during guest migration

This experiment exercises the [independent guest transfer](writer.md)
on one Linux host. Use two AArch64 QEMU virt systems with the Buildroot
profile, a private switch and three local etcd members. Keep the original
two board slots. Each trial has a separate store, credential directory,
volume set and workload. Use the [runbook](runbook.md) and run sequentially
per checkout.

```sh
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
cargo test -p xtask
make test-host
make qualification-checkpoint-controller-restart
make qualification-checkpoint-controller-loss
make qualification-checkpoint-readback-outage
make qualification-checkpoint-claim-timeout
make qualification-cluster-claim-revision
```

### Decision and authority

One approach is to retry a promotion when its response is missing. The
caller cannot infer whether an unacknowledged commit succeeded. Another
approach is to give a fresh controller access to both machines and have
it query runtime state. That gives it access to all QEMU memory and still
leaves a race with another controller. The lab keeps a surviving board
supervisor and serializes a separate one-use dispatch claim in etcd.

```text
 source guest suspended and reaped
              |
       supervisor with QMP ---- destination paused, NIC disconnected
              |                                   |
   operation identity + digest                    | after permit only
              v                                   v
       controller processes                 private link, dispatch
              |
           mTLS
              v
 etcd owner, source fence, audit, cooldown and activation keys
```

The [supervisor](../../xtask/src/qualification/handoff/checkpoint/import.rs)
checks the imported guest against the export, computes the cut digest,
keeps process custody, and owns the only dispatch path in this trial.
The [ownership process](../../xtask/src/qualification/quorum/decision.rs)
receives a bounded request on inherited standard input. Each process
starts without its predecessor's reply. It uses etcdctl and the lab
controller identity. It receives no QMP file descriptors or guest RAM
in the request. All processes share the trusted builder UID. This split
tests failures and provides no security boundary against that UID.

The replacement compares the immutable source fence digest, staging
audit, owner, absence of a claim and cooldown in the store. A staged
cut can be promoted once. The transaction writes owner, promotion audit
and leased cooldown together. The source fence, owner, audit and claim
are durable keys without TTL. Elapsed cooldown never grants permission.

A second transaction requires the committed owner, both audit entries,
matching fence digest, active cooldown and an unused activation key.
It writes the cut and claimant PID. The PID correlates observations on
this host. It supplies no authentication. The supervisor checks the
claimant and unchanged owner revision, the single claim version and
absence of a lease. It confirms that the receiver remains paused with
an idle port and unchanged disk. A missing reply after claim consumes
the permission. There is no exactly-once execution guarantee.

### Faults and recovery

Both tests require SIGKILL with no reply at the staged barrier and after
commit. The process injects the signal into itself immediately after
etcdctl returns at the selected barrier. The supervisor checks process
exit, the fault marker and zero response bytes. Requests with an altered
digest must fail before and after commitment. A stale rollback is tested
with the source already reaped.

The restart test launches two replacement processes before waiting for
either. They must return opposite decisions, and the supervisor must
match the winning PID to the stored claim. The scheduler may serialize
the transactions. The test requires a single permit, a denied replay
and successful memory, disk writer and TCP checks after activation.

The loss test also pauses a second member after startup has already
removed the first. A controller must time out against the surviving
minority with empty stdout. The test resumes the peer and verifies
ownership. The next controller dies after claiming the permit. An
additional replacement must receive a denial. The paused target is
killed and reaped with its NIC still disconnected. The lab confirms
no running writer and no changes to the frozen disk or target copy.
Ownership remains recorded on the dead target.

If the controller or store cannot confirm permission, keep the receiver
stopped. Do not clear the claim or resume the old source. Retain the
private logs and inspect the activation key, owner and fence before
disposing of the lab. Reproduction uses fresh identities and disks.
Neither scenario survives loss of the QMP supervisor, its credentials
or storage. Physical fencing, remote dispatch and production recovery
from an uncertain launch remain unqualified.

### Observed failures during development

A [single-replacement run](dec20/checkpoint-controller-restart-FZEAcq.json)
dispatched after 4.899 s. The guest echoed the challenge and reported
completion of the background HTTP job but returned no awake marker within
40 s. That failed the trial. Subsequent runs on intermediate sources
did return the marker. The old command combined file comparison, sleep
and command substitutions in a short-circuit expression. The transcript
cannot establish which operation failed or whether output was lost.
The new challenge uses shell reads for the token and clock, preserves
the delay and emits the failing step if one returns an error. The
host still checks the original token, shell PID and increasing uptime.
A successful repeat does not rule out intermittent console loss.

A [minority trial](dec20/checkpoint-controller-loss-tj8DlS.json) and [repeat](dec20/checkpoint-controller-loss-AxmIbE.json)
failed the harness because it expected only a client-side deadline.
The controller returned no stdout and etcd reported a
[server timeout](dec20/controller-timeout.txt). The harness now requires
exit code 1, empty stdout and an exact terminal client deadline or
server timeout line. A transport or certificate error cannot satisfy
this test. Loss after claiming a permit still requires a separate
signal and replay check.

### December 20 receipts

The following runs used the [host implementation changes](dec20/controller-source.sha256)
relative to 438738859d. The two private builds ran on madmax under
concurrent load. See the [toolchain and profiles](runbook.md).

The [restart result](dec20/checkpoint-controller-restart-WlgMZF.json)
and [selected events](dec20/checkpoint-controller-restart-WlgMZF.jsonl)
show owner revision 7 and claim revision 8. PID 3446174 won. PID 3446181
and the later replay both received denials. The shell retained PID 136
and the disk advanced from four to fourteen records. Dispatch took
4.778 s, the shell responded at 8.273 s and the full challenge finished
at 19.923 s. The observed write gap was 6.928–6.940 s, rounded outward.
Only dispatch came within five seconds. None of these intervals directly
measures CPU downtime.

The [lost permission result](dec20/checkpoint-controller-loss-MWSMZP.json)
and [selected events](dec20/checkpoint-controller-loss-MWSMZP.jsonl)
show three SIGKILLs and zero response bytes on the minority timeout.
The sole stored claimant died before replying. The supervisor denied
dispatch and reaped the board. Four source records remained, with
target-2 recorded and zero active writers.

The [ordinary transfer](dec20/checkpoint-warm-writes-NBI0N1.json)
and [selected events](dec20/checkpoint-warm-writes-NBI0N1.jsonl) used
the same wake checks and no controller fault. Dispatch took 3.583 s
and the shell responded at 7.562 s. Both complete disks were verified.
The separate [store restart](dec20/cluster-restart-3h1EW2.json)
on an intermediate checkout tested loss of the store processes with
the supervisor alive. No trial killed both the supervisor and store.

The [second restart](dec20/checkpoint-controller-restart-1PCrJg.json)
and [events](dec20/checkpoint-controller-restart-1PCrJg.jsonl) show
one permit, dispatch at 4.130 s, shell response at 8.128 s and a
5.884–5.895 s write gap. The destination reached fifteen records.

The separate [supervisor crash suite](supervisor.md) kills the QMP
supervisor while an outer process retains the local store and child
inventory. The default ends after reservation cleanup. The recovering variant retains ownership through a cold boot.

The [custody matrix](custody.md) retains quorum outside the failed
subreaper. Both the decision and the original disk must survive locally.
The process that hosts the test and owns etcd survives every fault.

### Revision-bound claims

The disposable ownership worker has separate promotion and claim paths.
A promotion request can change ownership and cannot acquire a permit.
The supervisor first confirms the owner, transition audit and cooldown
together and checks lease lifetime. A claim request carries the resulting
common modification revision. Its write requires all three modification
revisions to match, in addition to the value, source fence and vacant
activation checks. The claim key remains durable. The PID is a local
correlation field. The post-commit readback and these checks are visible
in the [receipts](dec21/readback-outage/README.md).

The readback-outage scenario stops the second surviving voter after
promotion and refused reversal. Three snapshot requests must time out
with zero reply bytes. The board supervisor checks for a paused receiver,
an idle private NIC and an unchanged volume before continuing the voter.
The outage duration includes timeout detection and these checks. Only
a fresh successful readback and an empty activation slot permit the
replacement race. A failed readback alone gives no permission to run.

### Activation timeout procedure

Keep the switch disconnected and guest paused. A timeout can precede a
successful write. Preserve the cut and owner revision. With quorum restored,
conditionally put the cut with the suffix `-retired` in the empty activation
slot at the same owner revision and fence. A prior successful claim wins
against this write. Read the resulting record and require the exact cut
and timed-out PID or the retirement value, one creation, no subsequent
modification and no lease. Reject duplicate claims and rollback. Reap the
receiver and check both disks. Do not clear the key, resume the source,
reissue the permission or infer that writes never happened from the
timeout. If evidence disagrees, retain the fence for manual reconciliation.

The claim-timeout scenario exercises this path with a real proposal.
Controller-loss separately probes the committed state without requesting
activation during the partition. It kills the claimant after a successful
write once quorum returns. The claim-revision test uses four isolated
stores without guests to exercise same-value updates and vacant-slot
retirement deterministically. All stores are private to the harness.
