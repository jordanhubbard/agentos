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

## Overlapping frozen RAM dumps with verification

The [checkpoint exporter](../../xtask/src/qualification/handoff/checkpoint.rs)
keeps the VMM paused and its original guest frame order. It breaks each
validated extent into at most 32 MiB pieces. The supervisor issues one
QMP pmemsave at a time in its private directory. It verifies the byte
count, opens the file, removes the name and hands the descriptor and
logical offset to a scoped worker. The channel has zero queue slots.
While the worker handles one piece QEMU may dump the next. At most
64 MiB of these temporary dumps can coexist per export. That limit
excludes the 512 MiB source checkpoint, runtime buffers and page cache.

On the source the worker appends in order and reads back exactly the
new range through a separate descriptor. It checks total length and
syncs the assembled file before returning. The importer still hashes
the complete file before copying RAM. The receiver performs a second
independent QMP export and hashes its own dumps directly. Both streams
must contain the instance token, including across chunk boundaries.
The existing SHA-256, state, disk and fencing checks still gate dispatch.
No native guest capability, mapped memory, controller credential or QMP
socket is passed through this channel. The worker runs inside the same
trusted host process, with no protection boundary against the supervisor.

The source remains stopped until it is reaped. This is stop-and-copy.
The change overlaps host work within the pause. It does not track dirty
pages. On failure the sender closes, joins the worker and propagates
the error. Partial files stay in private scratch and cannot authorize
a cut. The new direct host dependency memchr 2.8.3 (Unlicense OR MIT,
also present transitively) searches for the instance token. Check the
resolved version on dependency updates. It has no target runtime role.

Use the prerequisites above. Run each command serially within a checkout.

```sh
cargo test -p xtask ordered_ram_spans_fail_closed
cargo test -p xtask fragmented_readback_checks_length_token_and_order
make qualification-checkpoint-warm-writes
make qualification-checkpoint-warm-writes-spare
make qualification-checkpoint-warm-writes-retry
make qualification-checkpoint-warm-writes-loss
```

The first three writer cases now perform the same guest HTTP callback.
The final one injects loss after the ownership transaction and before
activation. Keep the application receipt distinct from the console
challenge, which deliberately sleeps. The interval between host-visible
records includes the writer's own sleep. An ordinary functional pass
does not assert a five-second service result. For the separate retained
bundle procedure see [independent load](receiver.md#reproduction).

### December 20 timing comparison

[Trial records](dec20/ram-timing.jsonl) are from private Linux checkouts
based on 58cfa1fbcb. The [control changes](dec20/latency-control.sha256)
enable the same HTTP receipt on ordinary handoff. The [candidate
changes](dec20/latency-pipeline.sha256) add bounded dump overlap and
token search together. These runs cannot isolate the effect of either
change alone. Each series used two checkouts, with one starting on an
ordinary handoff and the other starting on spare replacement, alternating
three trials per checkout. Runs overlapped other builds, QEMU trials and
the soak. They are observations under varying load on one host.

Medians below are milliseconds across three trials per row. RAM times
refer to the data transfer and verification stage only. Dispatch,
application receipt and shell are measured from the first suspension
attempt. The write column uses the upper sampling bound rounded up.

|Path|RAM out / back|Dispatch|HTTP|Shell|Write gap|HTTP < 5 s|
|---|---:|---:|---:|---:|---:|---:|
|Control ordinary|1014 / 790|3556|5241|8483|5019|1/3|
|Control spare|946 / 750|3588|5624|8842|4729|0/3|
|Pipeline ordinary|605 / 391|2646|4429|7653|4486|2/3|
|Pipeline spare|603 / 389|2990|5300|8799|4551|1/3|

The pipeline read 17 spans per side across two physical extents.
All six candidate dispatches were below five seconds. The service
criterion failed for both inventories. In FsFnlh the dispatch took
2646 ms, the receipt 10459 ms and the upper write interval 5189 ms.
That leaves 7813 ms between dispatch and receipt. The evidence does
not identify where the delay occurred. Task
task_23aa2039ce4d4dd5838059fe039bd183 tracks the missing measurements.

The separate two-slot retry after staged loss took 9051 ms to dispatch
and 10735 ms to application receipt. Loss after ownership commit left
target-2 recorded with zero writers and no activation. Across the
twelve timing runs and the two-slot retry, all 216 acknowledged records
were present on the target disks. No retry of the original download
was observed. Each successful handoff verified matching source and
receiver RAM, the frozen disk and the guest's resumed writes.

[Retained load controls](dec20/ram-import.jsonl) used one independently
pinned manifest. On separate private copies, changing the byte at offset
33554432 and reducing ram.bin by one byte both caused a component
rejection before any process launch. Importing the original on a fresh
receiver matched all 512 MiB and the disk digest without starting a
source or activating the guest. Only receipts and private diagnostic
logs were retained. Test-only guest memory and disk bundles were removed.

### Interrupting the copy

Run `make qualification-checkpoint-ram-loss` in the same private lab.
This [final revision](dec20/ram-loss-source.sha256) adds a separate
fault scenario. The harness kills and reaps its own source QEMU after
the first span, then requires the next QMP read to fail. It joins both
workers before checking the partial files. A [real run](dec20/ram-loss.json)
left exactly 32 MiB of RAM in scratch. The private disk copy matched
the source with three records. Neither the disk nor a manifest was
published. The quorum rejected an attempted transition from a nonexistent
staged cut with a fabricated digest. A linearizable read found no
source fence. The owner stayed reserved-1. Blank volume, paused CPU
and disconnected NIC checks passed on both sides of that transaction.
The receiver exited without activation. The owner is intentionally left
unresolved until the disposable lab closes. This is fail-closed behavior
under forced source death. No guest survives that trial.

[Confirmation runs](dec20/ram-confirm.jsonl) after adding fault injection
delivered ordinary and spare application receipts in 3257 and 5088 ms.
The spare again missed five seconds. All 31 acknowledged records were
present. Keep these two runs separate from the comparison above.

## Timing the split HTTP transaction

Run `make qualification-checkpoint-warm-writes` and
`make qualification-checkpoint-warm-writes-spare` as above. The
two-slot `-retry` path uses the same observer. Each starts a private
QEMU switch and the original guest HTTP job. The host still checks the
split download and callback digest. After the job finishes, a second
guest checksum covers the complete two-byte success response. These
checks exercise a workload inside Buildroot. Guest migration requires
no cooperation from the HTTP job.

The [relay](../../xtask/src/qualification/handoff/checkpoint/relay.rs)
follows the [QEMU stream framing](https://github.com/qemu/qemu/blob/v10.2.0/net/stream_data.c).
Both forwarding threads start after quorum commit. Each thread keeps
at most 128 samples in memory. It reads only the framing and the first
54 bytes for classification, skips the rest for observation and forwards
all bytes. Selection requires the configured 10.0.2.15 guest and
10.0.2.100 forwarder, TCP port 80 or 81 and plain unfragmented IPv4.
Only the service number, flags, data length and host monotonic time at
the read completing each frame reach the trace. Multiple frames can
share a timestamp. The lab operator already controls the private switch
and memory. No guest gains a reader or access to another link. Keep
artifacts private since timings and lengths reveal activity.

`relay.outbound` follows the guest toward the switch. `inbound` is
the reverse. `filtered` counts other frames. Overflow increments
`omitted`. Invalid framing disables parsing while forwarding continues.
An unfinished frame sets `partial`. The observer never waits for a
collector. Joining the threads after shutdown publishes the event.
A failed digest callback also triggers collection before returning
the error. Abrupt harness death can lose the entire observation.

All host microseconds share the suspension origin. `submit_us` and
`submitted_us` bracket writing the second 8192 bytes into the host
socket. `application_us` ends at receipt of the callback headers.
`intervals_us` is null for incomplete observations, an unexpected
response-tail volume or missing ordering evidence. Forwarding and
integrity checks remain independent of attribution. Read the first
data-to-ACK interval as overlapping the data span. It cannot identify
which bytes were acknowledged. The final interval from the first
callback response data to an outbound FIN can include repeated frames.
Neither observation proves when a guest process ran. No TCP sequence
numbers, addresses or packet bodies are emitted by this observer.

`http_guest_uptime_s` samples guest /proc/uptime immediately after
download, after hashing and after the callback client returns. Differences
include scheduling and shell work. Guest time can advance at a different
rate from host time. Never subtract across those clocks. A host digest
receipt alone cannot establish when the client received the reply.

### Relay comparison on December 20

The [trial ledger](dec20/http-relay.jsonl) uses the same A57 TCG,
512 MiB Buildroot, private 64 MiB disk and local mTLS quorum as the
RAM campaign. All builds used the [control inputs](dec20/ram-loss-source.sha256)
on 58cfa1fbcb. The following source hashes replace or add files for
each series. Each pair of ordinary and spare transfers ran in separate
scratch trees with overlapping builds, other trials and the older soak
on this host. These are small samples under variable contention.
Differences between groups cannot isolate the cost of observation.

|Trial prefix|Change|Ordinary dispatch / receipt ms|Spare dispatch / receipt ms|
|---|---|---|---|
|relaybase|46bd50babf control|2616 / 4476, 2619 / 3650|2955 / 4671, 3042 / 4976|
|relaypilot|[Relay only](dec20/relay-ce.sha256)|2732 / 4730, 2672 / 4334|2988 / 3733, 3056 / 3706|
|relayclock|[Add guest samples](dec20/relay-fg.sha256)|3168 / 5184, 2596 / 4276|2909 / 5045, 3833 / 4845|
|relayobserved|[Check reply and report intervals](dec20/relay-observed.sha256)|2881 / 3623, 2636 / 3939|3176 / 7419, 2918 / 4813|

In hWYeKe the switch-side stream carried 8192 bytes over six data
frames by 3208 ms, then another 1460 bytes at 6204 ms. The next
observed outbound ACK came at 6206 ms. The volume check correctly
withheld attribution. The callback SYN at 6390 ms had a SYN-ACK
74 microseconds later at this relay. A second SYN appeared at 7413 ms
before callback data at 7420 ms rounded. Both guest digests passed.
These observations are consistent with retransmission. They cannot
identify which packets were lost or delayed. In TdYCXb the callback
headers arrived in 3939 ms but the reply-to-FIN interval was 1556 ms.
The five-second service criterion remains open.

The separate [interval pilot](dec20/relay-final.sha256) uses the prefix
`relayfinalh` and predates the reply checksum despite the trial name.
The host receipt in its ordinary run took 5673 ms. Both this run and
relayclockf1 saw two inbound callback data frames with over 4.5 seconds
from first response data until outgoing FIN. The recorded guest
callback intervals were 5.67 and 5.76 guest seconds respectively.
Task task_0dcb692ebaca4294a7e39b2b93f3d4ec follows RX delivery and
virtual interrupt timing inside the receiver.

Across the 14 observed ordinary and spare trials, seven saw two
outbound callback SYNs. Time from first SYN to outbound request data
was 1015–1480 ms in those seven and 7–95 ms in the seven with one SYN
(rounded). The first inbound SYN-ACK appeared 53–109 microseconds
after the first SYN in all 14. These are host relay observations.
No sample overflow or malformed stream was reported. This association
does not establish a driver fault or explain the earlier unobserved
FsFnlh outlier. The two-slot retry is excluded from this comparison.
