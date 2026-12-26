# Serial pressure after the PL011 receive fix

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Original paired measurement](../trace-paired/README.md) ·
[UART input regression](../trace-donate/README.md)

## Ordinary full-frame service

The [gate](gate.txt) ran on the [driver and target inputs](gate.inputs)
of 42fa280b60 with the existing local SDK v0.8.0 release and QEMU
10.2.1. The local Cargo.lock hash is recorded separately because
this workspace supplies an ignored lockfile. The gate exited zero
with 25 Arm, ten RISC-V and ten x86 QEMU PASS lines. The optional
RemoteOS SDL check skipped for lack of its binary. The subsequent
EFI storage and host reader changes have their own tests.

The [30 launches](timings.json) took [1,011.73 seconds](result.json)
on CPUs 24–27. Concurrent tests included the gate and installed guests.
All 28 successful boots had scheduling receipts for 2 ms per 50 ms
on the requester, service and collector. Each included 100 paired
generations. The other two failed the one-second drain deadline.
No retry replaced either failure.

|Gate|Boots meeting both cost limits out of 30|
|---|---:|
|Direct publication|14|
|Batch and drain|22|
|Combined|21|
|All three|10|

[Boot 8](8.log) emitted 49 peer lines and [boot 11](11.log) emitted
15 before failure. In both, the corresponding batch appeared after the
failure line. The measurement spans the traced request through observed
drain, including scheduling delays. These failed logs do not isolate
the source of delay. The [new replay](replay.json) retained exactly
the same successful measurements and counts, with an explicit failure
and original log digest for each deadline. A missing or conflicting
launcher verdict cannot support that diagnosis.

## Packed trace lab

[Apply this patch](packed/packed.patch) only in a disposable copy.
The producer emits Pddd for a validated direct reply. Bddd introduces
16 lowercase hexadecimal digits. Digit i contains the actual denial
bits for calls 4i through 4i+3, starting at the least significant bit.
The collector only expands records on the child parent ring with
generation 001–100 and exact length. The host checks the expanded
lines against every expected outcome. The original ring, anti-overwrite
behavior, single wakeup, quotas, clock and deadlines stay in place.
An untrusted producer can misreport its own results.

The [host check](packed/host.txt) includes a walking denial bit,
all approvals and all denials, malformed records and a different writer.
An [initial compile](packed/build-failure.txt) lacked the ring contract
in host mode and treated unused target helpers as errors.

|Pilot|Direct rate loss / p99 change|Batch|Combined|
|---|---:|---:|---:|
|[1](packed/1.log)|1.74% / 5905.46%|0.45% / 3.53%|0.45% / 3.54%|
|[2](packed/2.log)|2.96% / −91.03%|0.76% / 1.28%|0.82% / 1.26%|
|[3](packed/3.log)|−0.72% / −9.35%|0.94% / 1.34%|0.95% / 1.21%|

Pilot 1 traced p99 spent 2,897,081 of 2,897,334 ticks inside IPC.
Its plain p99 was 48,245 ticks. Even zero-cost publication at that
sample would miss the limit. This observation alone cannot attribute
the wait to a particular scheduling context.

## Reproduction

Follow the [build setup](../../runbook.md) and use a separate private
build tree for each variant. Check the [ordinary source manifest](inputs).
The first two commands are normal regression runs. The remaining commands
use the lab patch, with PROOF set to this directory's absolute path.

```sh
taskset -c 16-23 make gate QEMU_TEST_SSH_PORT=12941 QEMU_TEST_TIMEOUT=300
taskset -c 24-27 make qualification-trace-paired
git apply "$PROOF/packed/packed.patch"
mkdir -p _build/tmp
gcc -Wno-unused-function -include platform/include/platform/log_ring.h -Wall -Wextra -Werror -DAGENTOS_TEST_HOST -DAGENTOS_TRACE_PAIRED -I kernel/agentos-root-task/include tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o _build/tmp/packed
timeout 10 _build/tmp/packed
timeout -k 20 500 taskset -c 28-31 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

For the independent packed trial, run the following from the patched
checkout with RUN set to a new absolute directory. Analysis can run
in the unpatched checkout with the updated reader. The ordinary
qualification path rejects the lab receipt. The lab reader accepts
only archived data and requires the unique packed marker.

```sh
mkdir -m 700 "$RUN"
for i in $(seq 1 30); do
  rc=0
  timeout -k 20 480 taskset -c 28-31 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=240 >"$RUN/$i.log" 2>&1 || rc=$?
  echo "$rc" >"$RUN/$i.rc"
  sha256sum _build/qemu_virt_aarch64/agentos.img >>"$RUN/images"
done
AOS_TRACE_REPLAY="$RUN" make qualification-trace-packed-replay
```

## What can a faster writer change?

The [interval experiment](phases/intervals.patch) retains elapsed
time from the existing request and reply timestamps for every direct
call. The [reader](../../../../xtask/src/qualification/trace_ipc_floor.rs)
requires 100 ordered rows, both rank checks in both modes, matching
experimental receipts and each interval at most its corresponding
total. The separate [diagnostic report](phases/report.jsonl) sorts the
100 traced IPC intervals again and compares them to the actual plain
totals. This gives the fastest possible traced distribution if all
post-return work took zero time and every observed IPC duration stayed
unchanged. Validation remains mandatory in real operation.

|Trial|Median validation and publication ticks|Plain p99|Traced p99|Traced IPC alone p99|
|---|---:|---:|---:|---:|
|[Ordinary 1](phases/ordinary1.log)|263.5|43,835|2,971,044|2,906,620|
|[Packed 1](phases/packed1.log)|187.5|2,890,179|111,785|32,554|
|[Ordinary 2](phases/ordinary2.log)|250|2,869,020|3,007,468|2,799,817|
|[Packed 2](phases/packed2.log)|196.5|2,760,261|2,760,756|2,760,556|
|[Ordinary 3](phases/ordinary3.log)|236.5|67,862|227,882|46,962|
|[Packed 3](phases/packed3.log)|199|132,452|305,069|304,760|

Even that optimistic distribution misses direct p99 in ordinary boot
1 and packed boot 3. In ordinary boot 3 both observed direct gates
failed and both optimistic gates passed. The per-boot medians for
post-return work are smaller in all three packed runs. Time off CPU
is included, workload ordering can affect subsequent IPC and storing
intervals can perturb timing. These six additional runs are excluded
from both campaigns.

To reproduce, alternate ordinary and packed three times on CPUs 20–23.
Apply the packed patch first when applicable. Then apply intervals.patch
from phases and run the same single-boot Make target. The Rust test
`cargo test --locked -p xtask --lib direct_ipc_floor -- --nocapture`
checks the archived logs. Removing a row or increasing an interval
above the corresponding total is rejected.

## Independent packed campaign

The [30 additional launches](packed/series.images) produced one
image hash. Each process exited zero. All 30 logs passed the [packed
reader](packed-series.json) with distinct numeric sequences, ordered
outcomes, correct quotas and timings within the functional deadlines.
The [cost gate failed](packed-series-result.json). The longest
observed request-to-drain interval was 46,943,347 ticks, about 751 ms.
The host rejected replay without an input directory. Replaying the
ordinary series in packed mode rejected the 28 functional logs for
missing the required marker and preserved both failed processes.

|Observed per-boot result|Ordinary|Packed|
|---|---:|---:|
|Completed protocol|28/30|30/30|
|Direct cost pass|14/30|17/30|
|Batch cost pass|22/30|17/30|
|Combined cost pass|21/30|17/30|
|All cost limits|10/30|10/30|
|Median of direct rate losses on completed boots|3.56%|1.77%|
|Completed boots missing direct rate|11|5|
|Completed boots missing direct p99|7|9|

The trials used different CPU sets and ran under changing host load.
The lower observed median does not establish causality. None of the
rate or latency limits changed. Keep the current service and ring
format in production.

A useful lower bound also exists in the ordinary campaign records.
If both distinct traced requests ranked first and second by total
latency each spent at least 110% of the plain p99 inside IPC, then
the second slowest traced IPC is already at or above the limit.
Holding all those IPC intervals fixed, removing every post-return
tick would still miss the strict target. This applies to ordinary
boots 14, 24, 27 and 29 and packed boots 1, 3, 7, 8, 10, 15 and 24.
It is a sufficient condition only. It cannot rule out effects of
earlier work on the next IPC. Future measurements need to separate
time waiting for a service, CPU replenishment and host preemption.

## Full ordinary series replay

The 28 successful logs are now archived as numbered gzip files with
their original process receipts. Boots 8 and 11 retain their uncompressed
failures. Run from the repository root with the locked host dependencies.

```sh
cargo test --offline --locked -p xtask ordinary_pressure_archive_preserves_failures_and_order
```

The test runs each receipt and log through the ordinary paired reader,
compares the complete per-boot JSON (including the digest or failure),
and counts guest durations of at least 25 ms at 62.5 MHz. Each cell
contains 1,400 direct observations. The first call is traced in odd
generations and plain in even ones.

|Direct call|First in pair|Second in pair|
|---|---:|---:|
|Plain|27|31|
|Traced|39|34|

Both positions contribute to long observations. These counts alone
do not isolate the contribution of call order, earlier work or tracing.
The test keeps both deadline failures and the 10/30 cost outcome.
