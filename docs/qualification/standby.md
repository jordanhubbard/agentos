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

## Receiver network IRQ timing

The [execution receiver](../../platform/guest-vmm/guest_vmm.c) has one
vCPU and four GICv2 list registers. Each network queue completion can
raise SPI 18 (virtual IRQ 50). When a list register is loaded, the
[distributor](../../libvmm/include/libvmm/arch/aarch64/vgic/vdist.h)
clears software pending. The IRQ can still occupy that hardware slot.
An RX completion immediately after TX could therefore place the same
level in a second slot. On the first observed control the VMM advanced
TX from 11 to 12, then RX from 15 to 17. The IRQ slot mask changed
from 1 to 3. Both slots required maintenance.

[ARM MMIO registration](../../libvmm/src/arch/aarch64/virtio_mmio.c)
now provides an in-flight check using the boot vCPU shadow. The
[network backend](../../libvmm/src/virtio/net.c) sets the queue cause
without clearing the configuration bit. Both queue and carrier paths
defer reinjection while this IRQ occupies a slot. On maintenance the
[VGIC handler](../../libvmm/src/arch/aarch64/vgic/vgic.c) frees the slot
before calling the existing device acknowledgement callback. A new
cause arriving after guest ACK but before maintenance is still visible
and can reassert the level. This change covers these network producers.
It makes no general claim about other virtual devices, guest-written
distributor registers or concurrent vCPUs. PCI does not use this hook.

### Trace boundary and reproduction

Run the warm writer, spare and retry targets as for the HTTP relay.
The lab uses the [execution-only layout](../../kernel/agentos-root-task/include/contracts/guest_export.h)
after import consumed and cleared the distributor page. No mapping,
capability or IRQ is added. The observer already has access to all
receiver memory. This diagnostic is unavailable in release profiles.
No trace is fed into an import or used for ownership decisions.

A single VMM producer stores an initial sample, then changes after
fault handling and pumping, wake notifications and maintenance for
network IRQ 50. Each fixed 16-byte entry is published before advancing
the count. The [reader](../../xtask/src/qualification/handoff/checkpoint/rx.rs)
takes a prefix after checking the guest reply. It validates the format,
count, flags and counter order. In `receiver_rx.events` each array holds
elapsed receiver microseconds, RX and TX last indices, interrupt status,
list register mask, software pending and reason. Reason 0 is a state
change, 1 activation, 2 notification and 3 maintenance. The last two
describe the triggering exit. The state is sampled after processing.
Multiple completions can coalesce. These observations cannot resolve
a transition entirely inside an exit or prove that one particular
frame reached an application. Receiver counter time, Linux uptime and
host relay time have separate origins. No raw packets, capabilities or
guest addresses enter this trace.

After 255 entries, further events increment a saturating loss counter.
No tracing IPC or serial operation occurs in the sampling path. The
writer qualification requires both cursors to change, a wake and a
maintenance exit, no duplicated slot samples and zero reported loss at
the snapshot. The host preserves the event before evaluating progress.
This is a qualification failure criterion, independent of data-plane
forwarding. An earlier guest failure can prevent collection altogether.

### Driver wake and IRQ acknowledgement

The former endpoint NBSend could return without delivering a wake if
the mux was making a RAW call or between its last poll and receive.
The [root task](../../kernel/agentos-root-task/src/main.c) now grants
the driver only send rights on the bound mux notification for this
direction. The mux services coalesced guest, driver and native bits.
The signal communicates readiness. Counts and ownership remain in the
queues. An untrusted sender with this right can still induce work.

During export tests the [driver](../../services/net-service/net_pd.c)
signals inside RAW_OPEN before replying. The [standby check](../../xtask/src/qualification/handoff/checkpoint/warm.rs)
requires the mux observation after primary attach while disconnected.
Suppressing that one test signal in a private build yielded
`missing precommit driver wake` before a cut or activation. This
exercises an occupied receiver without relying on external traffic.

The register-array test in [test_net_host_fanout.c](../../tests/platform/test_net_host_fanout.c)
first failed because polling acknowledged the interrupt. A completion
between ring scan and acknowledgement could go unnoticed until another
poll. The IRQ path now acknowledges observed MMIO causes before scanning,
and the initial clear precedes offering RX buffers. RAW polls leave the
interrupt alone. The corrected 15-case test passed. See the
[virtio MMIO interrupt registers](https://docs.oasis-open.org/virtio/virtio/v1.2/virtio-v1.2.html).
This test checks driver operations, without modeling physical interrupts.

### Reproducing the receiver trials

Use the [lab setup](runbook.md) with the ARM checkpoint inputs and
the private etcd quorum. Run sequentially in a fresh checkout.

```sh
test -e Cargo.lock || cp docs/qualification/dec20/receiver-cargo.lock Cargo.lock
sha256sum -c docs/qualification/dec20/receiver-ordered.sha256
make test-x86-net-host lint-source test-guest-ring-cut-host
cargo test -p xtask
make test-host
make gate QEMU_TEST_TIMEOUT=300 QEMU_TEST_SSH_PORT=12779
make qualification-checkpoint-warm-writes
make qualification-checkpoint-warm-writes-spare
make qualification-checkpoint-warm-writes-retry
make qualification-checkpoint-warm-writes-loss
make qualification-checkpoint-ram-loss
```

The [partial export](dec20/checkpoint-ram-loss-mGiDnt.json) stopped
at 32 MiB. The source was reaped, false commit refused, owner reserved-1,
no running writer. [Receiver loss after commit](dec20/checkpoint-warm-writes-loss-2km92g.json)
left target-2 recorded, no activation, no link and no running writer.
The cold replacement trial rxretry1 instead replaced a failed staged
receiver before commit. Dispatch took 9.519 s, application receipt
11.179 s and console response 14.398 s. Records advanced from 4 to 17.
All three timings missed five seconds.

### December 20 receiver comparisons

The [trial ledger](dec20/receiver-rx.jsonl) records one run per line,
including failures. Use `trial` as the key and `run` for the lab directory.
Local serial, event and result captures reside under
`_build/evidence/receiver-rx/<run>/`. A spare's first receiver has its
own primary/events.jsonl. The wake count includes both logs. The trials
overlapped other builds, guests and the old soak. These ranges describe
observations on this host. They do not bound future latencies.

[Inputs](dec20/receiver-rx.sha256) list the runtime and harness files
changed since 58cfa1fbcb plus Cargo.lock. The [variant list](dec20/receiver-variants.txt)
gives overrides by group, with base denoting the file at 58cfa1fbcb.
The trace controls used ab or ce according to checkout suffix, the IRQ
fix used fh or g (a and b used g). The wake pilot used the same target
changes across checkouts with host-only test differences. The last
[ordered checks](dec20/receiver-ordered.sha256) change just two host
Rust files. For redo, faster and absent apply nic-a, all-b and negative
respectively to the ordered inputs.

The table excludes failed starts and counts transfers with more than
one outbound callback SYN. The final column counts callback receipts
at or above 5,000,000 microseconds. Dispatch, guest prompt response and
write visibility have separate clocks and success criteria.

|Trial prefix and change|Runs|Multiple SYNs|Callback range (ms)|Misses|
|---|---:|---:|---:|---:|
|rxbase, trace only|4|2|3549–5934|2|
|rxfix, coalesce IRQ|4|2|3617–7539|1|
|rxnet, plus short network period|4|1|4905–7062|3|
|rxio, plus short network and serial period|4|3|4581–5652|3|
|rxserial, only serial shortened with IRQ fix|4|2|3786–4672|0|
|rxwake, IRQ fix and persistent driver wake|4|0|3295–4670|0|
|rxverify, require observed wake including one retry|5|0|3365–12492|2|
|rxack, add IRQ acknowledgement change|6|0|3406–5047|3|
|rxcombo, shorten network pair and serial driver with rxack|4|0|3677–4689|0|
|rxmatched, repeat rxack with concurrent period trials|4|0|3604–4921|0|
|rxnic, shorten only network pair with rxack|2|0|4885–4886|0|
|rxall, shorten seven services with rxack|4|0|3437–4122|0|
|rxretry, on-demand replacement with rxack|1|0|11179|1|

The four controls had 64 samples with the same network IRQ in multiple
slots. Coalescing eliminated those observations but repeated SYNs
remained. No repeated callback SYN was observed in the wake or ack
groups. That association cannot establish a lost packet. Even with
one SYN, rxackc1 took 1,014,406 µs between first data and ACK at the
relay. The first RX change occurred 1,001,825 µs after activation in
the receiver trace. These intervals have distinct origins.

The short period used 1 ms per 100 ms with additional refill slots
instead of 10 ms per second. The seven-service build selected NET_PD,
NET_VIRT, SERIAL, SERIAL_VIRT, VIRTIO_BLK, BLK_VIRT and BLOCK_SERVICE.
It reduced observed shell waits to 6124–6792 ms from 7822–8399 ms in
the concurrent default cohort. Every one still exceeded five seconds.
Extra scheduling context storage, interference and performance under
saturation need separate qualification. The shipped scheduling policy
is unchanged. Follow task_06968ef7a8ea4250a1c28aa755e146a3.

### Stop ordering and failure controls

In rxnica3 the first spare-path board reached IMPORT_READY and the
network mux logged attachment. There was no wake marker before QMP
stopped the board. These are independent services. The transcript
alone cannot distinguish delayed service from a lost signal. The
remaining planned fourth run in that sequence did not start.

The ordered host harness waits up to 20 seconds for the wake after
locating the receiver page and still requires the VMM state, QMP pause,
disconnected socket and blank disk. The code rechecks the transcript
after stopping. With the test signal removed, rxabsent1 still failed
before a cut. With the original NIC-only scheduling variant, rxredo1
repeated the failed spare case and preserved progress with a 3733 ms
receipt. The original failure stays in the ledger.

Before this host change, [abort](dec20/checkpoint-warm-writes-abort-tDLpbI.json)
kept the source running with ten records. [Active crash](dec20/checkpoint-warm-writes-recovery-ZHthnY.json)
found 14 records after 13 acknowledgements and reached fresh service
in 29.078 s. A complete unacknowledged write may survive. The cold
restart tests do not promise continuity of memory or TCP connections.

After the change, [abort](dec20/checkpoint-warm-writes-abort-0YN66z.json)
kept the source running with nine records and [partial export](dec20/checkpoint-ram-loss-5eeRiv.json)
again denied false commit at 32 MiB and left zero writers.
Reproduce the two additional scenarios with
`make qualification-checkpoint-warm-writes-abort` and
`make qualification-checkpoint-warm-writes-recovery`.

[Loss after commit](dec20/checkpoint-warm-writes-loss-KmEAte.json)
retained target-2 with no activation, connection or running writer.
[Recovery after active crash](dec20/checkpoint-warm-writes-recovery-vUlqJg.json)
found all 13 acknowledged records, re-established fresh service at epoch
3 after 24.913 s and ended with zero writers.

### Final measurements with ordered observation

Of 64 distinct starts across all builds, 61 completed with unique
workload IDs. Two deliberately suppressed wakes and the scheduling
failure above account for the rest. A completed transfer can still
miss its timing objective. All 61 had matching source and receiver
RAM hashes, a disk digest, increasing guest uptime, matching final
and acknowledged record counts, both network cursors moving, no
reported RX loss and the expected guest digest of the callback reply.
No corrected run sampled multiple IRQ 50 slots. The four trace-only
controls ran before the duplicate rejection was enabled.

The rows below use the default scheduler and ordered host harness.
Times are milliseconds after the start of the stopped transfer.
The disk column is the upper estimate of the across-cut write gap
rounded up, which includes the writer's own sleep.

|Trial|Scenario|Dispatch|Application|Disk|Shell|Full challenge|
|---|---|---:|---:|---:|---:|---:|
|rxordered1|Ordinary|2973|4893|5763|8366|22108|
|rxorderedc2|Ordinary|2672|4704|4387|7925|19592|
|rxordered2|Prebooted spare|3136|5242|5172|8451|20361|
|rxorderedc1|Prebooted spare|3972|4811|4900|8030|20986|
|rxordered3|On-demand replacement|10441|11727|11672|15170|27618|

The three additional NIC-only trials (rxredo) took 3733–5169 ms to
receipt. The three seven-service trials (rxfaster) took 4035–4679 ms,
with shell responses at 6734–7370 ms. No repeated callback SYN was
observed in these eleven ordered transfers. The five-second goal
remains open.

## Receiver scheduling and native IPC

These are diagnostic images for the host-local Buildroot experiment
above. Start with an environment free of image overrides, including
`NATIVE_RUST_TEST`. Use a different build tree per concurrent trial.
The source keeps its normal PD set and scheduling. The
[receiver builder](../../xtask/src/qualification/handoff/checkpoint/import.rs)
selects a period profile for the execute-import build only.

```sh
make qualification-checkpoint-warm-writes AOS_RECEIVER_PERIOD=block
make qualification-checkpoint-warm-writes AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-warm-writes-spare AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-warm-writes-loss AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make test-guest-gic-failure
make test-native-rust
```

|AOS_RECEIVER_PERIOD|Shorter scheduling contexts|Extra SC storage (bytes)|
|---|---|---:|
|default or unset|None|0|
|net|net_pd, net_virt|1792|
|serial|serial_pd, serial_virt|1792|
|block|virtio_blk, block_pd, blk_virt|2688|
|log|log_drain|896|
|seven|net, serial and block groups|6272|
|eight|seven plus log_drain|7168|

Each selected service retains 1% of a CPU. Its reservation changes
from 10000 µs per 1000000 µs to 1000 µs per 100000 µs. The 7-bit
minimum SC grows to 10 bits with extra refills. These counts exclude
allocator fragmentation, test PDs and build overhead. The diagnostic
root reports completed configurations and bindings via serial IPC
before starting the guest VMM. The host checks the exact multiset
against the requested profile. A failed log or driver can block that
report and fail the trial. The report adds serial traffic to the boot.
A valid report establishes binding, not realized CPU utilization.

With `AOS_RECEIVER_IPC=1` the receiver also has two native PDs, each
with a separate default reservation. Compare pressure variants with
one another to hold aggregate reservation fixed. The C client loops
without a delay, checking all 120 message registers against the Rust
server, four malformed calls per round and a network request that must
return ERR_NETWORK. The server has no native network attachment or CC
relay. The client uses serial to report each batch of 16 successful
rounds. The harness compares the paused board with its transcript after
teardown, rejects gaps and drops a batch from the progress estimate
for a possible in-flight serial write. The pressure check applies to
successful execution through the challenge. Aborted or fenced trials
can stop earlier. This exercises concurrent IPC demand. It does not
measure maximum throughput, prove queue saturation or bound starvation.

Read `receiver_period` in events.jsonl and `evidence.native_ipc` in
result.json. Keep `application_us < 5000000` as a separate per-trial
requirement. Dispatch, completion of the digest callback, maximum
observed write gap, shell probe with a one-second sleep and full
challenge completion measure different events. Functional acceptance
alone cannot qualify timing.

### Six-run service check

On Linux run `make qualification-receiver-series`. Use one idle build
tree. The [series runner](../../xtask/src/qualification/receiver_series.rs)
starts three ordinary and three spare runs in alternating order with
the seven-service profile and native IPC enabled. Each trial has a
540 s limit. Normal qualification prerequisites apply. Reserve extra
space for retained logs. No physical devices are involved.

The outer run directory contains trial-N.log with the individual
evidence path. The series requires six distinct workloads and clean
guarded exits. A functional failure stops the sequence. A callback
deadline miss leaves the individual transfer intact, continues the
sequence and fails the final command. Inspect series.json for timing
and progress data when all six transfers completed. A successful series
can only establish its own six observations. Include all other attempts
when evaluating the candidate.

### Concurrent transfer measurements

[Trial evidence](dec20/receiver-period.jsonl) covers independent QEMU
processes on one shared host. Other builds, qualification and the
earlier mixed soak also ran. This is a stress comparison with varying
host load. It cannot establish a causal ranking between profiles.

All six loaded transfers below had the seven-service profile, continuing
guest writes and an in-flight HTTP request. The spare tests killed the
first staged receiver and used a separately admitted, paused board.
The last row instead booted another board on demand. Timing is in ms.
The disk gap is the upper estimate rounded up, including the writer's
sleep. The last column excludes the first IPC batch after the cut.

|Run|Path|Dispatch|Callback|Disk gap|Shell|Challenge|Native rounds, min|
|---|---|---:|---:|---:|---:|---:|---:|
|CsJZmw|Ordinary|2839|3964.169|4041|6664|17024|1296|
|rzWp7H|Ordinary|2659|3984.363|3912|6665|16769|1120|
|55GHuH|Ordinary|3213|5622.793|5441|8317|18962|960|
|BJoG1W|Spare|3521|4623.900|5638|7328|18460|1088|
|rKqOWk|Spare|3143|3980.680|4114|6408|17040|1152|
|4mI1GG|Spare|3568|4968.381|6023|7426|18152|1056|
|MpoAmu|On demand|10383|11508.866|11594|13938|23769|1168|

The candidate missed the callback requirement in 55GHuH. Across those
six ordinary and spare runs, three write intervals exceeded five
seconds and every shell probe exceeded five seconds. The slow ordinary
run spent 922892 µs between first and last submitted data observations
and 1391175 µs between last data and the callback SYN. The first
data-to-ACK interval of 615346 µs overlaps the data span. The relay
saw 172 µs from request to reply. These timestamps alone do not
distinguish CPU delay, queueing and guest scheduling. See
task_38c97faff1aa4d60b4f206cbc618d5b8 for that investigation.

### Host CPU observations during receiver activation

On Linux, a diagnostic operator may set `AOS_RECEIVER_CPU=1` for the
ordinary, retry or prebooted spare warm writes test. Keep the prerequisites
above and one active build per checkout. Choose CPU numbers inside the
test account's allowed set. The mask applies to the whole lab including
the quorum and build. No CPU is reserved. Repeat with the variable unset
at the same mask and retain every failed trial.

```sh
export AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
taskset -c 6,8,10,12 make qualification-checkpoint-warm-writes
AOS_RECEIVER_CPU=1 taskset -c 6,8,10,12 make qualification-checkpoint-warm-writes
AOS_RECEIVER_CPU=1 taskset -c 14,16,18,20 make qualification-checkpoint-warm-writes-spare
AOS_RECEIVER_CPU=1 taskset -c 22 make qualification-checkpoint-warm-writes
taskset -c 22 make qualification-checkpoint-warm-writes
```

The [sampler](../../xtask/src/qualification/handoff/checkpoint/scheduling.rs)
uses the top-level host thread ID for the sole CPU in
[QMP query-cpus-fast](https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html#command-QMP-machine.query-cpus-fast).
The controller opens that thread's
[Linux schedstat](https://docs.kernel.org/scheduler/sched-stats.html)
under the destination child PID while it is paused. It keeps the same
descriptor throughout. An exited task cannot be replaced by reopening
a reused numeric ID. Only the lab operator may inspect these traces,
which expose process IDs, CPU affinity and workload timing. The host,
procfs, QMP and the controller are trusted. The experiment grants no
additional capability to a guest, agent or target service.

The first observation precedes destination activation. A separate
thread reads approximately every 5 ms and takes one final reading
after the application callback. The limit is 4096 readings. An error
or overflow fails attribution. No sampler thread survives the trial.
On successful collection `receiver-cpu.json` records the monotonic
microseconds before and after each read, CPU nanoseconds, run queue
wait nanoseconds and timeslice count. On early failure the in-memory
samples can be lost. The measured thread CPU time excludes setup on
the controller, the initial synchronous read, joining and serialization.

Each `receiver_cpu` interval uses the last read completed by its start
and the first read begun at or after its end. Include `early_us` and
`late_us` when interpreting the deltas. Counter updates may lag. The
reported spans overlap. Do not sum them or infer blocked time by
subtraction. `data_ack` measures first data to first observed ACK,
`data_span` first to last data, `last_syn` last data to callback SYN and
`syn_callback` SYN to host receipt. Missing relay coverage prevents a
successful measured receipt. Host vCPU time includes execution of
the emulated kernel and all PDs. It cannot isolate a guest scheduler,
a particular MCS budget, device emulation on other threads or packet
queue occupancy. These counters cover only the tail of the transfer.

#### CPU affinity trials on December 20

[Results](dec20/hostcpu.jsonl) and [counter samples](dec20/hostcpu-samples.jsonl)
cover a shared 32-logical-CPU Linux 7.0.0-48 host, QEMU 10.2.1 TCG,
one A57 vCPU, Buildroot ARM64, a 512 MiB guest, 64 MiB disk and the
local three-voter mTLS lab. The seven-service receiver ran native IPC
throughout. The mixed soak and other builds ran concurrently. Affinity
constrains available CPUs without fixing contention. Some trials were
concurrent on separate masks. Timing comparisons are descriptive.

All times below are ms. Gap is the upper bound from the two disk
observers. Shell includes a one-second guest sleep. CPU and wait cover
submission through callback, with bracketing uncertainty in the receipt.
Cost is the sampler thread CPU reading. IPC is the minimum completed
rounds after activation. Each included four malformed denials and a
network refusal.

|Run|Allowed CPUs|Path|Dispatch|Callback|Gap|Shell|CPU|Wait|Cost|IPC|
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
|HHisiY|6,8,10,12|ordinary control|2879|3651.879|3789|6367|—|—|—|1296|
|WFwkoV|6,8,10,12|ordinary|2513|3270.350|3521|5970|150.639|0.396|2.986|1280|
|09Oun0|14,16,18,20|ordinary pilot|3068|4678.086|4306|7592|368.520|2.971|10.117|1008|
|ZVOcVU|14,16,18,20|spare|3225|5097.595|4529|7804|281.578|5.602|11.861|1040|
|K3kzia|22|ordinary control|6902|8791.651|9297|11543|—|—|—|784|
|rXDM1R|22|ordinary pilot|7876|10843.237|12093|16105|307.216|260.669|12.643|768|

All six passed the guest checks and released ownership. Three missed
the five-second callback target. Single-CPU dispatch alone exceeded
that target both times. In ZVOcVU, the 1269.137 ms last-data to SYN
window included 235.267 ms CPU and 5.397 ms recorded run queue wait
with 2.452 ms total sampling margins. Waiting to run on the host
does not account for most of that interval. Other emulator threads,
guest scheduling, virtual timer delivery and queue starvation remain
open. The widest observed sample gap was 10.384 ms. No stable overhead
percentage or causal attribution follows from these pairs.

The [observer source](dec20/hostcpu-source.sha256) predates the
single-pass RAM staging change. HHisiY used the uninstrumented build.
09Oun0 and rXDM1R preceded automatic affinity capture and the earlier
option validation. Their masks come from taskset. The initial aTfZ7v
control failed before activation because the host Cargo directory
override redirected the Rust probe build away from its linker input.
The control retry used the checkout default. WFwkoV used an alternate
host Cargo path with the fixed target archive path. uhr5Pn rejected
an invalid observer setting. The observer remains opt-in.

[Fault controls](dec20/hostcpu-faults.jsonl) used the seven-service
IPC configuration without the observer. Abort EAE7Kd kept the source
running. Loss u3qpZA after 32 MiB of RAM left zero running writers and
refused a false commit. Death 1NVElU after commit retained target-2
ownership without activation. Recovery H45Ra9 booted cold at epoch 3
with a fresh network session and recovered 12 acknowledged records
in 26.574 s from loss to service. This is local crash recovery.
020hk5 rejected the observer option for the unsupported loss scenario.

### Cumulative download acknowledgement and receiver scheduling

Use the same private Linux lab as [file-backed v7 pre-copy](receiver.md#file-backed-v7-pre-copy).
Run separately with fresh directories. Preserve result.json, events.jsonl
and receiver-cpu.json under the printed evidence path.

```sh
export AOS_FP_SOURCE_RAM=file AOS_FP_VERIFY=parallel AOS_RECEIVER_CPU=1
make qualification-checkpoint-fp-precopy AOS_RECEIVER_PERIOD=seven
make qualification-checkpoint-fp-precopy AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
make qualification-checkpoint-fp-precopy AOS_RECEIVER_PERIOD=seven-vcpu
unset AOS_FP_SOURCE_RAM AOS_FP_VERIFY AOS_RECEIVER_CPU
```

In evidence.relay.intervals_us, first_data_to_ack still measures the
first observed ACK. For the final half of the established HTTP download,
download_tail.last_to_ack measures time from the relay's last payload
to a cumulative ACK at the exact end sequence. ack_to_fin measures
time from that ACK until the guest sends FIN. One segment may do both.
fin_to_syn runs until the callback connection begins. The three times
must sum to last_data_to_syn. They share the controller clock. Several
packets delivered together can have the same timestamp.

The [relay](../../xtask/src/qualification/handoff/checkpoint/relay.rs)
requires contiguous payload sequence numbers modulo 2^32, one observed
client port on the download, no reset and a single guest FIN covering
the last byte. A gap, overlap, missing ACK or ambiguous close suppresses
the extra breakdown. A null result is missing attribution. The coarse
intervals remain available when their own prerequisites hold. A partial,
invalid or overflowing trace invalidates both. The relay sees only
the post-link segment of this lab flow. It cannot authenticate a peer,
validate the original handshake or prove durable delivery.

For each of receiver_cpu.download_tail.last_ack, ack_fin and fin_syn
apply the same sample bracketing rules as for last_syn. A zero duration
can have nonzero counter deltas within the sampling margins. The FIN
can precede process exit. The last window can include shell scheduling,
digest calculation and callback startup. It cannot identify which
guest code ran or establish the cause of a delay.

### Guest callback scheduling during direct recovery

Use the [direct spare lab](volume.md#direct-restore-into-the-prebooted-spare).
No additional image or guest kernel build is required. Start with
the single-loss comparison, one fresh instance per command.

```sh
timeout 420 make qualification-fp-recovery AOS_FP_PREBOOT=direct AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_GATEWAY=hold AOS_FP_RECOVER=granted
timeout 420 make qualification-fp-recovery AOS_FP_PREBOOT=direct AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_GATEWAY=hold AOS_FP_RECOVER=granted AOS_FP_JOB=trace AOS_RECEIVER_CPU=1
timeout 420 make qualification-fp-recovery AOS_FP_PREBOOT=direct AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_GATEWAY=hold AOS_FP_RECOVER=granted AOS_FP_JOB=background AOS_RECEIVER_CPU=1
timeout 420 make qualification-fp-recovery AOS_FP_PREBOOT=direct AOS_FP_PRECOPY=copy AOS_FP_SOURCE_RAM=file AOS_FP_GATEWAY=hold AOS_FP_RECOVER=granted AOS_FP_JOB=background-plain
```

The first command leaves guest instrumentation and the priority
override off. Trace requires nice 0 for the FP probe. Both background
profiles use nice +10 for that probe only. The plain variant omits
guest counters. The host sampler is independent. Verify the witness
PID, start tick, running state and configured niceness before the cut
and again before requesting its final register dump. Keep the normal
FP integrity check and the original HTTP, disk and recovery checks.

The background shell samples itself after wget completes, after the
digest command and after the callback. It uses shell builtins and
stores the rows in guest memory until retrieval over the test console.
Read guest_job in result.json under evidence. The three samples begin
with user, system, waited-child user and waited-child system CPU ticks
from /proc/self/stat. If schedstat is true the remaining three fields
are shell runtime ns, run queue wait ns and timeslice count from
/proc/self/schedstat. Missing schedstat yields four fields per row.
Zero wait values alone do not establish lack of contention. Digest
and callback arrays are successive deltas in that order.

Never sum scheduler runtime and process ticks. The wait counters are
for the shell, not a child while that child runs. Tick resolution can
hide a short job. The two procfs reads in each sample are not atomic.
Host QEMU CPU samples and relay timestamps have a separate clock.
Keep observer CPU costs and instrumentation on/off results separate.
