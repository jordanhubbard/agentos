# Preparing a receiver before stop and copy

The [cold trial](execution.md) spent several seconds of the pause booting
a receiver. This experiment moves that cost before the first suspend.
It requires capacity for two 2 GiB emulated boards at once. Both run on
one trusted Linux host. Each has its own seL4 kernel and VMM. The only
guest tested here is the existing Buildroot AArch64 profile with 512 MiB
RAM, one Cortex-A57 vCPU, GICv2 and a 64 MiB raw virtio disk. No guest
patch or migration agent is used.

## Reproduce

Follow the [runbook](runbook.md) including the SDK, QEMU 10.2.1 and
three local mTLS etcd members. Use separate checkouts for concurrent
runs. The scenarios start and reap their own services.

```sh
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
make test-guest-ring-cut-host
cargo test -p xtask
make test-host policy-check
make qualification-checkpoint-execute-quorum
make qualification-checkpoint-warm
make qualification-checkpoint-warm-abort
make qualification-checkpoint-warm-retry
make qualification-checkpoint-warm-loss
```

## Authority and failure boundaries

```text
reserved-1    A runs shell + HTTP          B blank disk, private NIC, paused
     |        suspend, export, verify     |
     |        reap A, sync fence          |
staged-1      no source process           B populate disk, import, read back
     |                                    | CAS checks cut digest
target-2      source rollback refused      B attach NIC, dispatch, challenge
     |                                    | reap B, verify both disks
released                                  no running writer
```

The [controller](../../xtask/src/qualification/handoff/checkpoint.rs)
boots B to the detached import barrier before A prepares its memory and
writes its token. The [standby](../../xtask/src/qualification/handoff/checkpoint/warm.rs)
checks the paused disk against its original blank digest, length,
device, inode and link count. It copies the verified staged disk into
the already open file, syncs and hashes it again. The independent
[import checks](receiver.md) still require the instance marker through
the VMM block backend and full state readback. The test VMM waits up to
one millisecond for resubmission after a deliberate rejection before
yielding its scheduling budget. Host waits for short child processes poll
at 5 ms for the first 100 ms. Both changes affect timing comparisons.

The private NIC terminates at an unconnected lab socket peer. Pending
bytes or EOF fail the idle check at readiness, before commit and before
attachment. Only after [commit](../../xtask/src/qualification/quorum.rs)
does a bidirectional relay connect B to the switch. Shutdown closes both
streams and joins both workers. The switch and HTTP peer survive on the
host. No physical network address or route moves.

* Before suspend, killing B cancels the reservation. A must answer from
  the same shell and read the token after dropping caches. Only after A
  exits does the controller release the cancelled owner.
* After staging, killing B requires a process reap, three matching disk
  hashes, rejected stale rollback and confirmed staged ownership. A new
  B repeats preparation and import from the original cut. This path needs
  a surviving controller, storage, quorum and peer.
* After commit, killing B before attachment or dispatch leaves target-2
  recorded, both disks unchanged and zero writers. Do not roll back A.
  In the disposable lab discard the trial and start again. Unknown process
  state or lost quorum cannot authorize a retry.

The controller has QMP, RAM, storage and network access. Process exit
provides local fencing. This protocol cannot fence a partitioned host.
Keep images, console logs, keys and workload state private. There is no
production activation endpoint, dirty-page tracking, cross-ISA resume,
passthrough, crash recovery guarantee or extension of seL4 proofs.

## Evidence · December 20

Elapsed milliseconds from the first suspend attempt include the interrupt
rehearsal, deliberate rejection probes and readback. Dispatch is the
controller observing resume. The shell probe includes a one-second sleep
and reconnects the management channel. The final challenge also checks
256 KiB of guest memory through a new disk write and the split HTTP
download. None of these intervals measures exact network outage.

|Trial|Dispatch|Shell|Challenge|Guest uptime (s)|
|---|---:|---:|---:|---|
|[Cold control](dec20/checkpoint-execute-quorum-iNKXy4.json)|7195|9035|13230|23.37 → 25.47|
|[Warm pilot](dec20/checkpoint-warm-D4Fe7u.json)|4357|8225|15761|29.61 → 33.87|
|[Warm A](dec20/checkpoint-warm-2SpRX1.json)|3360|6199|10915|28.80 → 31.87|
|[Warm B](dec20/checkpoint-warm-j1XAFN.json)|3736|6834|15477|26.70 → 29.92|
|[Staged loss and replacement](dec20/checkpoint-warm-retry-bWPJE9.json)|7947|10756|16532|27.82 → 31.04|

The pilot predates the idle-socket guard and faster child polling.
Preparation to pause took 3978 and 4069 ms for A and B, excluding the
receiver build. Both met the 5000 ms dispatch target. Cold and retry
missed. All shell checks finished later than five seconds. Guest uptime
increased but did not track host elapsed time. Several builds and trials
shared the host. There is no 10 Gbit/s link result or latency bound.

[Pre-cut loss](dec20/checkpoint-warm-abort-DcePuD.json) and
[committed loss](dec20/checkpoint-warm-loss-lymX12.json) exercise
opposite sides of the fence. [Selected events](dec20/standby-events.json)
retain phase order, including earlier trials. [Changed code hashes](dec20/standby-source.sha256)
identify the final migration variant relative to 78089e4f4b. The local
archive is under `_build/evidence/dec20-standby`. Commands 29 and 33
ran ring validation, xtask (184 passing), host and policy checks.
MAC task_6d0b4524d16e490c9a3c91ebf136737a remains open for independent
host fencing and recovery.

## Regression after Intel profile changes

At 31522a7478 the [ordinary import](dec20/checkpoint-import-shRiqo.json)
kept the guest stopped. The [warm execution](dec20/checkpoint-warm-tpwJBK.json)
reached dispatch in 3465 ms, answered the shell probe in 6351 ms and
completed the challenge in 11597 ms. Guest uptime advanced from 25.82
to 29.02 seconds. No QEMU board stream was used. These are independent
runs in isolated checkouts on the same host.

[Pre-cut loss](dec20/checkpoint-warm-abort-SNMUUp.json) left A running.
[Staged loss](dec20/checkpoint-warm-retry-zYoEMB.json) required 7998 ms
to dispatch after replacement, 10877 ms for the shell and 15320 ms for
the full challenge. [Post-commit loss](dec20/checkpoint-warm-loss-MCfUR1.json)
left zero writers with the link disconnected. See [phase order](dec20/standby-repeat.json).

The [full gate](dec20/standby-gate.txt) ran on the 2990d55e25 migration
code in its own checkout. `make gate QEMU_TEST_TIMEOUT=300` exited zero
with 45 QEMU pass records and 71 VNET markers. This predates the Intel
diagnostic and CPU changes. Their [separate gates](rocky.md) and the
above import and handoff runs supplement that result. The full gate was
not repeated after the CPU changes.

## A third slot for staged receiver loss

The two-slot retry must rebuild a receiver after the first fails. To
test the cost of this dependency, run the writer controls below in the
[lab environment](runbook.md). Run sequentially per checkout. Allow at
least 6 GiB of board RAM for the spare case plus emulator, scratch,
guest export and build overhead. Each experiment uses a private QEMU
switch, three local etcd members and one supervisor.

```sh
cargo test -p xtask receipt_requires_complete_matching_download
make qualification-checkpoint-warm-writes-retry
make qualification-checkpoint-warm-writes-spare
```

The second command uses two 2 GiB slots and boots its replacement after
failure. The third reserves three. The capacity model is a fixed lab
inventory, with a single workload and no host memory enforcement. The
[store](../../xtask/src/qualification/quorum.rs) creates the third slot
key, owner transition and audit record in one etcd transaction. If a
competitor holds the slot the transition must fail and ownership must
remain admitted. After a successful reservation, competing acquisition
and stale release must fail. These are competing operations by the trusted
controller identity. They do not exercise separate tenant credentials.

The [supervisor](../../xtask/src/qualification/handoff/checkpoint.rs)
boots two receivers sequentially before suspend. Each reaches import
readiness with a separate RAM object, private blank disk, isolated socket
and QMP connection. The source remains running. Only the first receives
the initial disk staging. The supervisor kills and reaps that process
and verifies all three frozen copies before using the spare. The spare
must still be paused, have a silent NIC and retain its original blank
inode. All normal cut, readback and ownership checks still precede
activation. Only the committed target connects to the switch. The third
slot remains charged until the destination has exited. Release removes
it with the owner and a linearizable read checks absence. A progress
timeout never authorizes automatic release or dispatch. Keep failed
runs isolated and discard their scratch state after confirming all
child processes have exited.

### Application receipt

Both writer replacement paths run the same job. The original guest
downloads half an HTTP response before suspension and finishes on the
same connection after dispatch. It computes the file digest with its
stock sha256sum and issues a second HTTP GET carrying the digest to port
81 of the private QEMU forwarder. The supervisor checks that this channel
is quiet before supplying the tail. It accepts only a bounded request
with the expected digest and returns a short success response. The
receipt time runs from the first suspension attempt through receipt of
the request headers, including any retry, boot and new connection setup.
The shell challenge starts after this request. The original socket,
workload PID, clock, RAM contents and acknowledged records still have
their own checks. This receipt measures one application transaction
through a trusted host switch. It cannot establish general TCP continuity,
precise CPU pause or network performance between physical machines.

### Replacement timing evidence

[Selected trial records](dec20/spare-trials.jsonl) preserve run IDs,
ownership and slot evidence, RAM and disk hashes, HTTP and writer checks
and timing. Full receipts, logs and serial files on the builder are under
`_build/evidence/spare-1220/<run>/`. Treat this directory as private.
The base was 13c555ba48. Two independent checkouts alternated trial order
within each series. A and B used [the original RAM assembly path](dec20/spare-copy-source.sha256).
C and D used [direct receiver hashing](dec20/spare-source.sha256).
A and C ran spare, retry, spare. B and D ran retry, spare, retry.
Each run started its own control store and QEMU switch. Builds, trials
and an unrelated soak overlapped on the same host. The results describe
observed intervals under load. They do not isolate the effect of disk
or CPU contention. In particular the two readback methods did not run
under matched load. The early smoke runs FJk4VV and BdgJak predate the
application receipt and are excluded from that comparison.

All twelve functional trials passed. All 187 acknowledged records were
present on their respective target disks. RAM digests matched, no second
HTTP download request was observed and ownership was released after exit.
All six spare runs denied occupied admission, competing acquisition and
stale release, reused the recorded spare PID and verified slot release.
The table gives medians of three observations per row in milliseconds.
The final column gives the number of application receipts within five
seconds. Each write interval uses the upper end of its sampling window,
rounded up to a millisecond.

|Readback|Slots|Dispatch|Application|Shell|Write interval|Application within 5 s|
|---|---:|---:|---:|---:|---:|---:|
|Assembled A/B|2|8583|9996|13206|10447|0/3|
|Assembled A/B|3|3679|4547|7450|6314|2/3|
|Direct C/D|2|7725|9763|12984|9908|0/3|
|Direct C/D|3|3484|5151|8620|5067|1/3|

On the final code the extra reservation reduced median observed receipt
time by 4612 ms. All three dispatches with a spare were under five seconds.
Application receipts took 4244, 5151 and 6283 ms. Only one write interval
was below five seconds. None of the shell challenges finished that quickly.
Independent RAM readback on the receiver took 673–716 ms in these six
replacement trials. Eliminating an intermediate file saved a 512 MiB
write per receiver. The timing results do not establish a reliable latency
improvement from that change alone.

Keep the service target open under task_9b041bdde2ad45a4b311a23395127528.
Task task_70830a21dfe2421494514e99970f1f46 covers [supervisor failure](supervisor.md) and
reconciliation of reserved capacity. A durable key alone cannot stop a
running process or prove the old supervisor lost access.
