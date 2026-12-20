# Continuing a disk writer across a guest handoff

This extends the [warm receiver experiment](standby.md). Use the same
AArch64 Buildroot image, 512 MiB, one virtual Cortex-A57, GICv2 and a
fresh zeroed 64 MiB raw disk. Two independent seL4 systems and a private
QEMU switch run on one trusted Linux machine. The host controls both
disks, the switch, every QEMU process and three local etcd members.

## Reproduce

Use the [SDK and QEMU setup](runbook.md). These scenarios have no
physical network or disk dependency. Run sequentially in one checkout.

```sh
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
cargo test -p xtask reject_torn
make qualification-checkpoint-warm
make qualification-checkpoint-warm-writes
make qualification-checkpoint-warm-writes-abort
make qualification-checkpoint-warm-writes-retry
make qualification-checkpoint-warm-writes-loss
```

Only the harness may create the disposable media. Keep each printed
directory private. Restore nothing from a partial copy. After a failure
check process exits, fence and ownership events before reusing any
identity. A new run starts with a new instance and blank disk. Never
use the running system's block device for the console workload.

## What is checked

[Host controller](../../xtask/src/qualification/handoff/checkpoint.rs)
starts the existing split HTTP request before suspension. A workstation
Unix socket serves the request through the switch. The guest has already
received data and waits for the other half on the same TCP transfer.
The [writer](../../xtask/src/qualification/handoff/checkpoint/writes.rs)
runs as a background job in the guest's original shell. It writes
numbered records in 512-byte sectors starting at 8 MiB, syncs, records
guest uptime in RAM and sleeps one second, with a 64-record cap. There
is no guest migration agent, driver change or pause request. The shell
commands are a test load and use the existing guest utilities.

The host checks at least three records before the cut. The original
shell and its saved background PID must survive. After resume the live
worker must advance by two more records during the final measurement.
The [receiver](../../xtask/src/qualification/handoff/checkpoint/import.rs)
checks the HTTP digest, rejects extra request bytes observed at the
peer, checks the RAM digest and performs new block and network I/O.
The host reconstructs the entire original disk from zeroes, the test
token and the record prefix. It checks the whole destination against
that image plus the authorized token, RAM dump and later records.
Missing sectors, reordering, torn writes and extra bytes fail validation.
Uptime must advance at each sampled write. The experiment exercises a
periodic writer across suspension. It does not guarantee a cut during
a pending device request, freedom from regressions between samples,
fsync durability after power loss, or storage fencing across hosts.

## Evidence

Private logs are in `_build/evidence/dec20-writer`. The first scratch
build failed during editing. [First execution](dec20/checkpoint-warm-writes-w8psrZ.json)
wrote 4 then 14 records with dispatch at 3.486 s. Its startup count
check ran before the sequence file existed. Initialize the file first.
[Second run](dec20/checkpoint-warm-writes-LH4tnZ.json) wrote 4 then 13
records with dispatch at 3.401 s. The final harness additionally requires
the two-record advance after the receiver checks the worker PID.
[Original warm control](dec20/checkpoint-warm-gZsiZG.json) reached dispatch
in 4.686 s and answered the shell at 6.803 s.

Times are measured from the first suspend request, including a rehearsal.
Dispatch is the control plane's resume event. The shell check includes a
one-second guest sleep. Neither gives a bound on exact service outage.
The five-second goal applies independently of functional success.

### Failure outcomes

|Injected event|Observed result|
|---|---|
|[Abort before suspend](dec20/checkpoint-warm-writes-abort-Gpri3i.json)|Source stayed running. The same worker advanced at least two records after cancellation. Reconstructed source matched nine consecutive writes. The blank receiver stayed disconnected.|
|[Loss after staging](dec20/checkpoint-warm-writes-retry-TZT9pe.json)|First receiver reaped with zero running writers. Fresh receiver used the same frozen cut. Source had 4 records, final disk had 14. Dispatch 8.127 s, awake 11.192 s, challenge 22.848 s. Dispatch missed 5 s.|
|[Loss after commitment](dec20/checkpoint-warm-writes-loss-QLvI71.json)|Target killed while paused. No writer remained. Both disk hashes matched the frozen four-record source. The stale source rollback transaction failed. Owner remained target-2. No automatic restart.|

The [writer build hashes](dec20/writer-source.sha256) identify the fault
matrix. Scope is the test controller, reaped QEMU processes and local
quorum. File permissions do not stop the host from opening a second
writer. No split-brain proof covers external hosts or hostile controllers.

The [final ordinary run](dec20/checkpoint-warm-writes-h4elgQ.json)
retained PID 148, with four records on the source and fourteen on the
destination. Dispatch took 3.387 s, the shell answered at 5.745 s and
the full challenge finished at 18.187 s. Only dispatch met five seconds.

### Source-matched repeat

A repeat with [the candidate sources](dec20/final-source.sha256) used
the same workload, ordered-record validator and fresh disposable volumes.
The [normal transfer](dec20/checkpoint-warm-writes-VT8a8d.json)
preserved shell 137 and worker 149. The source had four records and
the destination fifteen. Dispatch took 3.454 s, the shell answered at
6.531 s and the challenge completed at 18.141 s. The HTTP peer observed
no second request. [Cancellation](dec20/checkpoint-warm-writes-abort-0vrxVH.json)
left nine verified records with the source. [Staging loss](dec20/checkpoint-warm-writes-retry-qy6IWq.json)
again required replacement. Dispatch took 7.815 s, shell response
10.896 s, full challenge 23.351 s and the destination had fourteen records.
[Post-commit loss](dec20/checkpoint-warm-writes-loss-DDSvMi.json)
again left zero running writers with four records. Dispatch exceeded
five seconds on both replacement trials.

### Host observation of write progress

The additional [observer](../../xtask/src/qualification/handoff/checkpoint/writes.rs)
opens the experiment's private raw files read-only and samples the 32 KiB
record area at nominal five-millisecond intervals. It checks the initial
prefix synchronously before the writer starts and before activating the
destination. The two observers run on one host monotonic clock. Their
threads stop on cancellation or scope exit and never send commands
to the guest. This adds host I/O and can affect timing.

For each boundary sector take the start of a read returning zeros as
the earliest possible transition and the end of a read returning the
complete expected record as the latest. An ambiguous read cannot narrow
this interval. The last source record and first new destination record
must straddle the independently verified frozen prefix. Subtract the
latest source time from the earliest target time for the lower bound.
The opposite endpoints give the upper bound. Both uncertainties and both
zero-based indices are in `records.visibility_gap` on the receipt.

This measures when writes become visible to another host reader. The gap
includes normal worker sleeps, guest scheduling and disk service. It does
not time a guest CPU pause or establish durable media completion. Guest
uptime samples, dispatch, shell response and end-to-end completion remain
distinct. Cancellation and committed loss have no successful handoff gap.

```sh
cargo test -p xtask observe_only_new_complete_sectors
```

Use the four writer commands above for the transfer and fault matrix.

### Observed write gap on December 20

The [implementation hashes](dec20/visibility-source.sha256) cover the
changed sources relative to 2196f5a2dd. All four runs used the same
Buildroot profile on madmax. The intervals below round outward to
milliseconds. Each row represents one run under concurrent QEMU load.

|Run|Verified records|Host write gap|Dispatch|Shell response|Full challenge|
|---|---|---|---|---|---|
|[Ordinary](dec20/checkpoint-warm-writes-XuLMkE.json) · [events](dec20/checkpoint-warm-writes-XuLMkE.jsonl)|4 → 14|4.784–4.795 s|3.410 s|5.759 s|16.907 s|
|[Replacement](dec20/checkpoint-warm-writes-retry-O2zBk8.json) · [events](dec20/checkpoint-warm-writes-retry-O2zBk8.jsonl)|4 → 13|9.383–9.394 s|7.479 s|9.576 s|20.191 s|

Both trials retained worker PID 148 in their respective instances. No
second HTTP request was observed. Both verified the full destination
disk and unchanged frozen source. The replacement spent 3.914 s on
another standby boot after staging loss and missed the 5 s dispatch
target. Only ordinary dispatch was within 5 s. The two runs do not
qualify a percentile or a hardware network objective.

[Cancellation](dec20/checkpoint-warm-writes-abort-DUXkhq.json) left the
original shell and worker with ten verified source records and
[released the reservation](dec20/checkpoint-warm-writes-abort-DUXkhq.jsonl).
[Committed loss](dec20/checkpoint-warm-writes-loss-xMF39Q.json) left
four source records and no running writer. The [ownership events](dec20/checkpoint-warm-writes-loss-xMF39Q.jsonl)
retain target-2 and reject stale rollback. Neither trial reports a
destination write interval.

### Recovery from loss of a running destination

Run `make qualification-checkpoint-warm-writes-recovery` with the
[local recovery setup](runbook.md#recover-a-transferred-guest-after-a-writer-crash).
The [controller](../../xtask/src/qualification/handoff/checkpoint.rs)
saves the loader and signed source image in private scratch space before
the importer build replaces the board outputs. It records and rechecks
both hashes. The saved software contains no live workload state.
The two-board reservation remains in force. The source has exited before
the destination receives authority and the destination has exited before
the cold board starts.

The [receiver](../../xtask/src/qualification/handoff/checkpoint/import.rs)
completes the transfer, tests the restored shell, memory payload and TCP
request, then asks the background writer for evidence of two more synced
records. The guest reports the length of a snapshot of its uptime log
and checks the original worker PID. The controller kills and reaps the
whole destination QEMU process without issuing a stop command to the
writer. The last check cannot establish which instruction was executing
at the instant of process death.

The controller requires the complete acknowledged prefix and accepts
additional contiguous whole records that arrived after that snapshot.
It reconstructs and compares all 64 MiB, including the memory payload
written at 4 MiB and numbered sectors starting at 8 MiB. Any torn sector
or unrelated modification fails the trial. The digest verified against
that reconstruction must match the new recovery copy and the former
target again before ownership changes. The frozen source must remain
unchanged.

The local store refuses promotion without a fence, binds the latest
digest to the target exit, rejects the older source digest and refuses
a second promotion or stale release. The new guest checks the final
sector and hashes 256 KiB of persisted data. It must lack the volatile
tokens, read both disk markers, write a third, sync and reach a new
gateway. The host checks the final disk and both prior files after
shutdown. The service interval starts before killing the destination
and ends on the new guest's successful challenge. It excludes the
final offline verification and release.

The original shell, RAM, TCP connection and running application are
lost on crash. The controller, quorum and host storage must survive.
A host capable of reopening these files or controlling QEMU remains
trusted. This is a local crash experiment. It cannot certify remote
fencing, power-loss durability, a controller restart or automatic
application recovery.

#### December 20 active writer evidence

The [final run](dec20/checkpoint-warm-writes-recovery-nJbjJ0.json) used
[these changes](dec20/active-writer-source.sha256) relative to abeae10a7f.
The [selected events](dec20/checkpoint-warm-writes-recovery-nJbjJ0.jsonl)
show the source and saved boot hashes, writer start, handoff, crash,
fencing, epoch changes and cold readback. Dispatch took 3.304 s, the
original shell answered at 5.140 s and the complete pre-crash challenge
took 14.799 s. Host write visibility spanned 4.116–4.127 s. The frozen
source held four records. The destination held all 14 acknowledged
records at process exit. Cold readback matched index 13 and the saved
payload digest. New service took 26.187 s after loss. The entire suite
including builds and setup took 173.553 s. The 120 s target applies only
to the loss-to-service interval.

The [ordinary control](dec20/checkpoint-warm-writes-7FqOBv.json)
[released ownership](dec20/checkpoint-warm-writes-7FqOBv.jsonl)
after 14 target records. The [pre-activation loss control](dec20/checkpoint-warm-writes-loss-4hBiAO.json)
kept target-2 recorded with no active writer and four source records.
An earlier development run recovered 13 records in 26.727 s before
the explicit sync count and disk digest pinning changes.

### Concurrent staging of the frozen disk

The host supervisor stops the source and checks the guest-written
instance identifier. A scoped worker syncs the source, checks the size
and copies the disk into a private partial file while the main thread
exports the guest registers, devices, interrupt state and RAM. The
worker deliberately corrupts the instance sector, requires digest
rejection, repairs it and checks again. Only the supervisor can rename
the copy and sync the directory after both jobs succeed. The private
scratch directory and stopped source remain trusted. Discard the entire
directory after failure. Never promote a partial file by hand.

Use `cargo test -p xtask frozen_copy_never_publishes_half_a_cut` for
short storage and lost export. Use `make qualification-checkpoint-warm-writes`,
`make qualification-checkpoint-controller-restart` and
`make qualification-checkpoint-controller-loss` for the full local
handoff and interrupted control paths. The three timings guest_export_ms,
disk_stage_ms and combined_ms cover just the parallel operation. The
older copy_and_export_ms starts before guest suspension. Both workloads
are stopped during the copy. There is no live dirty-page transfer.

#### Concurrent copy evidence

The [worker revision](dec20/frozen-source.sha256) is relative to
9488902976. The ordinary and controller trials preceded the unrelated
ISO metadata and QMP write adjustments. The active crash and standby
fault trials include those changes. The host can inspect or alter the
entire test. None of these scenarios tests a remote host fence.

|Scenario and receipt|Disk / guest / combined ms|Dispatch / shell ms|Write visibility gap, seconds|Outcome|
|---|---|---|---|---|
|[Warm](dec20/checkpoint-warm-writes-45j5I1.json) · [events](dec20/checkpoint-warm-writes-45j5I1.jsonl)|104 / 852 / 857|4156 / 7368|5.304–5.315|16 acknowledged and present|
|[Controller restart](dec20/checkpoint-controller-restart-crN0UE.json) · [events](dec20/checkpoint-controller-restart-crN0UE.jsonl)|167 / 939 / 945|3616 / 7089|4.807–4.818|14 acknowledged and present, one permit, duplicate denied|
|[Lost permit](dec20/checkpoint-controller-loss-PkTWFR.json) · [events](dec20/checkpoint-controller-loss-PkTWFR.jsonl)|105 / 877 / 883|Withheld|No target writes|Four source records, target-2 committed, no activation|
|[Active crash](dec20/checkpoint-warm-writes-recovery-o2HS8E.json) · [events](dec20/checkpoint-warm-writes-recovery-o2HS8E.jsonl)|114 / 882 / 886|3393 / 6614|4.506–4.517|14 acknowledged, 15 on disk, last index 14 confirmed after restart|

Each combined interval was shorter than the sum of its two stages.
These observations establish overlap. The five-second service goal
remains open. Write visibility spans include periodic writer sleep and
sampling uncertainty. Shell response includes a deliberate sleep. Neither
directly measures CPU downtime. The separate crash trial reached fresh
service in 28.232 seconds, losing volatile state. The extra record illustrates
why absence of an acknowledgement cannot establish absence of a write.

[Abort](dec20/checkpoint-warm-writes-abort-KbHAdj.json) before suspension
left nine source records and [released the reservation](dec20/checkpoint-warm-writes-abort-KbHAdj.jsonl).
[Replacement](dec20/checkpoint-warm-writes-retry-wX6wAb.json) after
[staged loss](dec20/checkpoint-warm-writes-retry-wX6wAb.jsonl) ran with
no writer until dispatch at 7492 ms. All 15 acknowledged records survived.
The gap was 9.608–9.619 seconds rounded outward. [Loss before activation](dec20/checkpoint-warm-writes-loss-rTKfsC.json)
[kept target-2 recorded](dec20/checkpoint-warm-writes-loss-rTKfsC.jsonl)
and left four source records without activating the target.
The [whole-board control](dec20/checkpoint-recovery-ncOhRZ.json)
used QEMU migration before a [separate cold recovery](dec20/checkpoint-recovery-ncOhRZ.jsonl)
in 25.969 seconds. Run it with `make qualification-checkpoint-recovery`.
