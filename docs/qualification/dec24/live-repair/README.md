# Live ARM receiver repair before ownership transfer

[Issue 475](https://github.com/jordanhubbard/agentos/issues/475) extends
the [December 21 test bed](../../dec21/live-migration/README.md).
Use that exact v7 EL0 profile and the same network, timer, page,
storage, quorum and cleanup checks. This is recovery of the paused
destination after the source has exited. It does not restart the
source or cover a crash after ownership transfer.

## Protocol and acceptance

The optional `protected` scan retains a 512 MiB rescue file while
the frozen source undergoes its last RAM sweep. Compare the complete
capture and sweep digests, synchronize the copy and directory, and
verify the opened rescue file during destination inspection. The host
controller, QEMU, local files, quorum, network relay and storage
providers remain trusted. The extra file contains private guest data
and must remain in the protected scratch directory.

For `repair` the controller flips a byte in the last receiver frame.
Before writing any recovered frame, require a mismatch, paused vCPU,
idle NIC, both ownership checks in the first fence and the rescue
descriptor matching the source digest. Rehash the complete stream
while writing all 256 frames. Require a new receiver export, overlapping
independent QMP and backing reads with the same digest, and a second
quorum fence. Only then proceed through the ordinary storage denial,
commit readback, write grant and dispatch checks. Replay requires 13
transactions before the commit readback in a repaired run and nine
in an ordinary run. Each extra pair must contain a rejected rollback
and successful staged-owner check in order.

Require three consecutive successful transfers, a shortened context
retry somewhere in the series, callback and final stop each below
5 seconds, and transfer below 60 seconds. An individual functional
pass can still miss these deadlines. A damaged rescue file or repeated
receiver mismatch must leave staged-1 in place, reap the receiver and
prevent write grant and dispatch. The unprotected damage test retains
[its existing refusal](../../dec21/live-migration/damage466/result.json).

## Trial history

All source overlays are relative to 2827e882fa on the same Intel
Linux host. The first build lacked the local NBD headers. Restoring
the prepared NBD tools, library and include paths fixed the build.
The original reader expected nine transactions even after repair.
It rejected valid commit readback until the two full fence sequences
were accounted for. Tests also remove each added transaction and
require replay to fail before producing a functional report.

|Implementation and run conditions|Application callbacks in seconds|Outcome|
|---|---|---|
|[Sequential capture](initial.sha256), three concurrent transfers|6.451891, 5.290124, 5.417668|[Functional](initial-series.json), no shortened retry, deadline missed|
|[Overlapping capture and pipelined restoration](overlap.sha256), sequential transfers alongside fault trials|4.686113, 5.902375, 4.739581|[Replay](overlap-series.json) covered retries and missed the deadline once|
|Same files with `taskset -c 0-15` on migration commands|5.437804, 5.232828, 4.885488|[Replay](core-series.json) missed twice|
|[Parallel rescue verification](precheck.sha256), first trial|4.446773|Single functional trial|

The performance cores were shared. Load, eligible cuts and network
timing varied. These observations do not isolate the effect of CPU
affinity. The [final files](final.sha256) add regression tests to the
parallel verification change. The locked xtask unit run reported
378 passes and one ignored test. All four live migration integration
tests and `make test-host policy-check` passed.

## Reproduction

Prepare the [host dependencies](../../receiver.md#planned-parallel-validation)
and a local checkout per concurrent job. Supply the NBD development
headers and library on the compiler search paths. Start with no AOS
overrides. Each invocation prints its evidence directory.

```sh
export TMPDIR=/var/tmp
for trial in 1 2 3; do
    AOS_FP_TARGET_SCAN=repair timeout -k 15 530 make qualification-live-migration || exit 1
done
AOS_FP_TARGET_SCAN=protected timeout -k 15 530 make qualification-live-migration
AOS_FP_TARGET_SCAN=repair-bad timeout -k 15 530 make qualification-live-migration
AOS_FP_TARGET_SCAN=repair-repeat timeout -k 15 530 make qualification-live-migration
cargo test --offline -p xtask --test live_migration
```

The two negative commands must exit unsuccessfully specifically at the
receiver rejection step. Inspect each result and event log. For a new
series supply the three fresh directories in chronological order as
space-separated FP_RUNS to `make qualification-check-live-migration`.
The event logs are local measurements from the trusted controller.
Clock console files contain workload counters. Guest RAM and disks
are excluded.

## Final measurements

Each row includes the same 512 MiB verification, storage migration
and live guest workloads. The columns are seconds. Stop is the upper
bound through dispatch. Callback begins with the first cut attempt
and includes retries and the retained peer's response. Transfer
excludes setup. Repair includes both fence checks, rewrite and final
scan, with input verification overlapped before repair.

|Trial|Transfer|Stop|Repair|Callback|
|---|---:|---:|---:|---:|
|[1](final475-1/result.json)|23.642870|3.581993|0.918373|4.415825|
|[2](final475-2/result.json)|22.955294|3.535994|0.809511|4.631404|
|[3](final475-3/result.json)|22.304824|3.574993|0.779489|4.789808|
|[4](final475-4/result.json)|26.326513|4.177220|0.795682|6.190048|

[The first three](first-three.json) finished within the timing limits
and advanced 4096 tracked pages each without recorded clock reversals.
The reader refused this batch because no context retry was shortened.
A fourth trial followed without dropping any prior result.

The [undamaged control](final-protected/result.json) returned its
callback in 4.015602 s. [A corrupt rescue](final-repair-bad/events.jsonl)
and [a second mismatch](final-repair-repeat/events.jsonl) both stopped
before commit and dispatch. Both negative results intentionally have
passed=false. Their regression test checks the retained staged owner,
reaped receiver and scratch cleanup.

**The [four-run series](series4.json) fails the callback deadline.**
Trial four exercised one shortened retry with a 23 ms wait. It
preserved page progress and monotonic clock samples. The relay
recorded 914.945 ms from first to last data and another 1011.031 ms
to the callback SYN. These intervals are part of the application
measurement. Do not subtract them to claim a pass. Investigate
receiver scheduling and the delayed guest TCP acknowledgment under
the same load. Physical network and machine effects are unknown.

Replay the retained measurements from the checkout root. Expect a
functional report, retry coverage and a nonzero exit for the deadline.
The final test-only extension also checks both negative results
against the same authority and cleanup criteria.

```sh
p=docs/qualification/dec24/live-repair
FP_RUNS="$p/final475-1 $p/final475-2 $p/final475-3 $p/final475-4" make qualification-check-live-migration
```

## Receiver scheduling experiment

The first trial batch stopped at compilation because the receipt
reader contained an invalid expression. After correction three fresh
trials used the opt-in `seven-refill-10ms` receiver. It schedules the
guest at 2500 µs per 10000 µs. The default receiver schedules the guest
at 25000 µs per 100000 µs. The primary monitor remains at 2500 µs per
10000 µs. The seven service contexts, guest priority, 56 extra guest
refills and 8064 additional scheduling-context bytes remain fixed.
This changes replenishment timing while preserving nominal CPU shares.
The import harness checks both the refill marker and the period
marker in the target serial output. Mixing the two profiles in one
series is rejected.

|Trial|Stop upper bound (s)|Callback (s)|Download FIN to callback SYN (s)|
|---|---:|---:|---:|
|[1](ten475-1/result.json)|3.575994|5.478457|1.500733|
|[2](ten475-2/result.json)|3.632227|5.385660|1.223237|
|[3](ten475-3/result.json)|3.552990|4.882336|0.838121|

The [first overlay](ten-first.sha256) and [later overlay](ten.sha256)
differ only in scheduling marker unit tests. [Series replay](ten-series.json)
confirmed a shortened retry and three functional transfers. Two callbacks
missed the deadline. The longest observed intervals came between the
download close and the guest's new connection. Relay timestamps cannot
separate time spent hashing, waiting to run, or handling guest networking.
The host also ran board regressions. The 10 ms option remains experimental.
The default stays unchanged.

```sh
AOS_LIVE_PERIOD=seven-refill-10ms AOS_FP_TARGET_SCAN=repair make qualification-live-migration
p=docs/qualification/dec24/live-repair
FP_RUNS="$p/ten475-1 $p/ten475-2 $p/ten475-3" make qualification-check-live-migration
```

## Protected transfers without injection

Three sequential trials on the [same files](clean.sha256) passed
[series replay](clean-series.json), including shortened retry coverage.
The host also ran board regressions. All three advanced 4096 tracked
pages, reported no clock reversals and used the default scheduling
profile. None needed a repair. The capture column measures elapsed
capture time overlapping the frozen sweep. It cannot be treated as
incremental downtime.

|Trial|Transfer (s)|Stop upper bound (s)|Capture (s)|Callback (s)|
|---|---:|---:|---:|---:|
|[1](clean475-1/result.json)|21.817981|2.831954|0.496075|4.033343|
|[2](clean475-2/result.json)|19.996985|2.830994|0.499448|3.839219|
|[3](clean475-3/result.json)|23.770843|3.207991|0.504843|4.324639|

```sh
p=docs/qualification/dec24/live-repair
FP_RUNS="$p/clean475-1 $p/clean475-2 $p/clean475-3" make qualification-check-live-migration
```

These results support the undamaged protected profile on this test
bed. For subsequent repair trials see [synchronous startup results](#synchronous-startup-results).

## Regression evidence

The [base gate](gatefinal475.txt) and [scheduling experiment gate](gate10.txt)
each passed 45 board checks. See [the scheduling overlay](gate-overlay.sha256)
relative to 7b78e9d3c0. The later reader diagnostic and extra replay
tests were checked separately. The final host run passed 378 unit tests
with one ignored, six live integration replay tests and the Make host
checks. Replaying the three undamaged records produced the retained
report byte for byte. The board gates cover the default build. The
opt-in scheduling profile was exercised by the three migration trials.

## Redistributing the primary reservation

The opt-in `seven-guest40` profile is confined to QEMU ARM execute-import
builds. The primary monitor uses 1000 µs of 10000 µs and the primary
guest uses 40000 µs of 100000 µs. The sum stays at 50% nominal CPU
share. The [contract](../../../../kernel/agentos-root-task/include/contracts/guest_scheduling_caps.h)
keeps the secondary guest at 25%. Manager reconstruction uses the same
client-specific policy. The four builds in `make test-guest-scheduling-host`
exercise both clients and scratch-slot cleanup with stubbed kernel calls.
Only the primary import path ran under seL4 here. Neither successful
guest reconstruction nor freedom from monitor starvation follows.

The first three trials used the same target code. [First build](share-1.sha256),
[host checks added](share-2.sha256) and [serial replay added](share-3.sha256)
record the source overlays on 2827e882fa. The reader recomputes the
profile from target.serial and checks the event against it. This checks
consistency of local evidence under a trusted host.

|Trial|Transfer (s)|Stop upper bound (s)|Repair (s)|Callback (s)|
|---|---:|---:|---:|---:|
|[1](share475-1/result.json)|21.941628|3.840992|0.819043|4.444537|
|[2](share475-2/result.json)|23.893181|3.825993|0.785371|4.593435|
|[3](share475-3/result.json)|23.037904|4.373994|0.821344|5.464035|

[Concurrent host work](share-first-three.json) included a board gate.
The third trial missed the callback limit. None exercised a shortened
retry. The [undamaged control](share-protected/result.json) responded
in 3.575503 s. [Invalid rescue](share-repair-bad/events.jsonl) and
[repeat damage](share-repair-repeat/events.jsonl) left the staged owner
in place. The default scheduling profile is unchanged.

For a separate comparison, wait for the regression gate to finish and
leave the existing ARM soak running. Run three transfers sequentially.
If none exercises a shortened retry, extend through the first such
retry or six total trials. Retain every trial irrespective of timing.
Use the original time limits, including all retries.

```sh
AOS_LIVE_PERIOD=seven-guest40 AOS_FP_TARGET_SCAN=repair make qualification-live-migration
```

### Sequential comparison on 57a266361f

The [regression gate](gate40.txt) passed 45 checks on the recorded
[overlay](gate40.sha256). After that gate ended, the [sequential
series](q40-series.json) ran on a clean checkout with the existing soak
still active. The shared host was not otherwise reserved.

| Trial | Shortened retries | Repair (s) | Final stop through dispatch upper bound (s) | Callback (s) | Transfer (s) |
|---|---:|---:|---:|---:|---:|
| [1](q40-1/result.json) | 0 | 0.824580 | 4.834987 | 5.730289 | 23.055131 |
| [2](q40-2/result.json) | 1 | 0.808183 | 4.118648 | 6.365663 | 25.862642 |
| [3](q40-3/result.json) | 0 | 0.797565 | 5.099994 | 6.476629 | 27.937706 |

All three advanced 4096 pages with zero reported backward clock steps.
All missed the five-second application limit. Trial 3 also exceeded
the dispatch bound. A functional pass does not qualify this profile.

For the next comparison retain the same sequential stopping rule,
limits and profile. Overlap ordered hashing with reads using two
1 MiB buffers and wait for storage and quorum subprocess exit using
the existing bounded transaction wait. Require the same three full
disk digests, verified ownership transitions and cleanup.

The [host changes](pipeline.sha256) on 57a266361f passed
`cargo test --locked --offline -p xtask` (378 unit passes, one ignored,
seven live replay passes), `make test-host policy-check` and the
[storage epoch scenario](pipeline-storage.json) in 58.862 s.
The first storage invocation lacked AOS_VOLUME_PIN and exited before
transfer. The rerun used the [generation-two procedure](../../volume.md)
with the existing fixture verified against saved hashes before and
after the run. This checks storage restart independently of the live
callback deadline.

### Pipelined disk reads on c9721f8280

Replayed the [three sequential repairs](p40-series.json) on 57a266361f
with the [storage overlay](pipeline.sha256). The first two trials
included one and two shortened context retries respectively. Every
transfer completed under 60 s and advanced all 4096 pages without a
backward clock sample. All final stop bounds passed, but two callbacks
exceeded five seconds.

| Trial | Early, committed, granted disk reads (ms) | First invalid volume response (ms) | Final stop through dispatch upper bound (s) | Callback (s) |
|---|---|---:|---:|---:|
| [1](p40-1/events.jsonl) | 36, 48, 40 | 104 | 3.811356 | 5.179321 |
| [2](p40-2/events.jsonl) | 38, 46, 41 | 858 | 4.760502 | 5.791587 |
| [3](p40-3/events.jsonl) | 40, 38, 40 | 85 | 3.515986 | 4.289949 |

The three disk checks together took 118–125 ms per transfer, compared
with 174–434 ms before the change. The invalid volume interval runs
from import-buffers-verified to wrong_volume_rejected. It includes
host and VMM scheduling, submission and a real boot-block read.
The event stamps alone cannot attribute it to any single component.

For the next series keep the same stopping rule and timing requirements.
Overlap reads of the paused receiver backing file with ordered digest
updates. Retain the entire guest token search, length and frame mapping
checks and independent QMP readback after repair. Record host CPU
samples with the existing diagnostic option.

```sh
AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-guest40 AOS_FP_TARGET_SCAN=repair make qualification-live-migration
```

### Receiver RAM and CPU diagnostics

The [RAM changes](frames.sha256) build on the storage overlay. The
host suite passed 379 unit tests with one ignored. The new backing
reader and the restore writer share a bounded two-frame pipeline.
Only the controller touches the file. The worker receives owned buffers
in guest physical order. A read failure closes the channel and joins
the worker before returning. The existing independent QMP path remains
on the controller. At two MiB per frame this costs one extra two MiB
buffer per backing scan.

The [initial three trials](frame40-initial.json) missed the callback
deadline and lacked retry coverage. Each preserved the current CPU
sampling windows in result.json and the underlying counters in
receiver-cpu.json. The live checker now recomputes those windows like
the recovery checker. It refuses a series mixing instrumented and
uninstrumented trials. Observer cost and process identifiers remain
reported metadata. Linux schedstat counts the host TCG thread. It
cannot identify the running guest thread or why execution slept.

| Trial | Callback (s) | First data to ACK (ms) | TCG CPU during that interval (ms) | TCG host run queue over entire callback window (ms) |
|---|---:|---:|---:|---:|
| [1](frame40-1/result.json) | 7.208780 | 1416 | 100 | 6.0 |
| [2](frame40-2/result.json) | 6.142447 | 893 | 51 | 4.0 |
| [3](frame40-3/result.json) | 5.772300 | 815 | 54 | 2.5 |

The CPU windows bracket packet timestamps with adjacent samples at
approximately 5 ms intervals. The second run also had a temporary
host wait-channel observer on the target QEMU threads. These samples
are diagnostic only. Do not attribute the gap to a particular lock,
device or guest scheduler based on them.

[Trial four](frame40-4/result.json) added two shortened retries. Its
callback took 6.165747 s. The [full series](frame40-series.json) met
the stop-through-dispatch limit in every run, and missed the application
limit in every run. Keep the original measurements alongside the
[replay including CPU windows](frame40-replay.json).

### Single-thread receiver comparison

The [diagnostic overlay](single.sha256) adds an opt-in receiver
accelerator setting for the planned pages profile. Keep the source
on default TCG and the destination on the same virt-10.2, Cortex-A57,
one-vCPU model. Set only the destination to tcg,thread=single.
Require replay to distinguish both launch commands and reject mixed
accelerators, changed CPU windows and inconsistent CPU sampling.
Keep the same three-to-six run stopping rule and all deadlines.

```sh
AOS_LIVE_RECEIVER_TCG=single AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-guest40 AOS_FP_TARGET_SCAN=repair make qualification-live-migration
```

Host regression passed with 379 unit tests, one ignored and nine live
replay tests, followed by `make test-host policy-check`. Replaying
the four default TCG records from a Linux checkout retained all four
deadline misses and reconstructed 644, 439, 341 and 434 samples.
The following command must produce the report and a nonzero exit.

```sh
d=docs/qualification/dec24/live-repair
make qualification-check-live-migration FP_RUNS="$d/frame40-1 $d/frame40-2 $d/frame40-3 $d/frame40-4"
```

The [single-thread series](single40-series.json) reached the six-run
cap on the same test host. Every trial verified the 4096 advancing
pages and reported zero backward clock samples. All six missed the
application limit and none exercised a shortened retry. The series
checker exits at the retry gate after emitting both outcomes. Leave
default TCG unchanged.

| Trial | Final stop through dispatch upper bound (s) | Callback (s) | Total transfer (s) |
|---|---:|---:|---:|
| [1](single40-1/result.json) | 3.966822 | 5.914632 | 26.130025 |
| [2](single40-2/result.json) | 3.859992 | 5.364023 | 26.281710 |
| [3](single40-3/result.json) | 3.929987 | 5.612956 | 26.624662 |
| [4](single40-4/result.json) | 4.173994 | 5.899137 | 27.818390 |
| [5](single40-5/result.json) | 4.208993 | 5.372964 | 26.476690 |
| [6](single40-6/result.json) | 4.545992 | 6.962798 | 26.617254 |

[Corrupt rescue](single40-repair-bad/events.jsonl), [second
mismatch](single40-repair-repeat/events.jsonl) and [unprotected
damage](single40-planned-parallel-damage/events.jsonl) each ended with
a failed move, the receiver reaped and staged-1 retained. No successful
target transaction, write grant, commit or dispatch was recorded.
Each result reports scratch removal and zero remaining children.
Repeat the command above with repair-bad, repair-repeat and
planned-parallel-damage as AOS_FP_TARGET_SCAN. Require the specific
failure "final receiver RAM mismatch, staged owner retained".

### Network replay on all 13 transfers

Replay the [disk pipeline](p40-final.json), [RAM pipeline](frame40-final.json)
and [single-thread receiver](single40-final.json) separately. The checker
binds the full retained relay and VMM traces to their event records,
checks relay timing arithmetic and recomputes the first RX and TX index
changes, IRQ slot bounds, wake and maintenance counts. Sequence numbers
are absent from retained packet summaries, so replay cannot repeat the
original packet-level TCP continuity check. No trace is tamper-proof.

All 13 passed the functional checks. Only p40-3 returned its callback
under five seconds. First RX queue progress occurred 20.888–1288.859 ms
after the VMM activation sample. First guest TX progress occurred
127.746–1430.311 ms after that sample. On the host the first data to ACK
interval ranged from 113.313 to 1416.306 ms. Never subtract times across
these clocks. The next useful measurement is the time spent waiting
for the host network driver, its virtualizer and the VMM separately
before the first RX index change. These results do not identify a single
cause or establish a production downtime bound.

```sh
make test-host policy-check
cargo test --locked --offline -p xtask
d=docs/qualification/dec24/live-repair
make qualification-check-live-migration FP_RUNS="$d/p40-1 $d/p40-2 $d/p40-3"
make qualification-check-live-migration FP_RUNS="$d/frame40-1 $d/frame40-2 $d/frame40-3 $d/frame40-4"
make qualification-check-live-migration FP_RUNS="$d/single40-1 $d/single40-2 $d/single40-3 $d/single40-4 $d/single40-5 $d/single40-6"
```

Host and policy checks passed, including 380 unit tests with one ignored
and nine live replay tests. Each of the last three commands intentionally
returns a nonzero status on this retained evidence. The host checker
changes do not alter the target binaries.

### Shorter service periods

The [seven-io10 overlay](io10.sha256) on 671880fdf2 selects a
100 µs budget per 10 ms in the QEMU AArch64 execute-import receiver.
This preserves seven one-percent service shares while shortening
the longest nominal wait for replenishment. The pinned seL4 source
has KERNEL_WCET 10 µs in src/plat/qemu-arm-virt/config.cmake and a
minimum budget of twice WCET at scale one in include/kernel/sporadic.h.
Require serial evidence for the actual service list after configuration
and binding. Keep the guest and monitor on the seven-guest40 split.
Build with the lock and toolchain above and run sequentially.

```sh
AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-io10 AOS_FP_TARGET_SCAN=repair make qualification-live-migration
```

[All three repairs](io10-series.json) resumed. One exercised a
shortened retry. First virtual RX index changes occurred 1290, 825
and 960 ms after activation. Callbacks took 7.373491, 7.719898 and
7.906568 seconds. The last two stop bounds also exceeded 5 seconds.
The serial logs confirm all seven shorter bindings. The timing failure
rules this profile out for qualification. Keep the original default.

### Private VMM diagnostic ring

[Seven-ring](ring475.sha256) on 671880fdf2 uses the seven-guest40
reservation. VMM printf output normally flushes to serial_pd by
synchronous IPC on each newline. For this explicit profile only,
switch printf after activation to the existing per-PD ring. The
host checks the attributed activation and virtio-net records and
rejects observed collector or producer loss. This checks delivery
of specific records, not completeness of every line. The host suite
passed 381 unit tests with one ignored and nine live replay tests.

```sh
AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-ring AOS_FP_TARGET_SCAN=repair make qualification-live-migration
```

[Three functional transfers](ring475-series.json) all missed the
application deadline. The first RX index changed after 322815, 201532
and 20166 µs. The third transfer used seven retries before the final
stop, including one shortened wait. Its final stop bound was 4.472595 s
and its callback took 7.680089 s measured from the first request.
The other callbacks took 5.415414 and 5.138147 s. These results
neither isolate a causal effect of the logging change nor qualify
a receiver profile.

[Bad rescue](ring475-repair-bad/events.jsonl), [repeat corruption](ring475-repair-repeat/events.jsonl)
and [unprotected damage](ring475-planned-parallel-damage/events.jsonl)
with seven-ring each retained staged-1 and reaped the receiver.
The negative replay tests also reject commit, activation or writer
events and verify the corresponding fault. No child remained.

### Timing the first receive

The [seven-path overlay](rxpath.sha256) on 6c96cea2fa keeps the same
ring and reservations and adds two local counter observations on the
dedicated standby. Read CNTPCT before the first successful driver
delivery and just before publishing the first received frame to the
VMM queue. Emit only the ticks through each service's existing ring.
The VMM's existing first record supplies the activation counter. Use
the first observed RX index change as the endpoint. These are ordered
stage observations on one isolated, initially idle link. They do not
identify packets or separate execution from scheduling or IPC waits.
The VMM offset is rounded down to microseconds. Do not compare
absolute counters to host time or across boards.

The first diagnostic transfer was extended to a full [three-trial
series](rxpath-series.json). The board gate was running concurrently.
Times below are in milliseconds except the final column.

| Trial | Activation to driver | Driver to queue | Queue to VMM | Shortened retries | Callback (s) |
|---|---:|---:|---:|---:|---:|
| [1](rxpath-1/result.json) | 5.962 | 101.059 | 44.837 | 0 | 5.143775 |
| [2](rxpath-2/result.json) | 6.655 | 200.362 | 3.638 | 1 | 4.901947 |
| [3](rxpath-3/result.json) | 25.073 | 100.571 | 5.036 | 1 | 4.604866 |

The series failed the deadline on trial 1. Host regression passed
382 unit tests with one ignored and ten live replay tests. The tests
remove a driver record and alter a single tick, requiring rejection.

```sh
AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-path AOS_FP_TARGET_SCAN=repair make qualification-live-migration
d=docs/qualification/dec24/live-repair
make qualification-check-live-migration FP_RUNS="$d/rxpath-1 $d/rxpath-2 $d/rxpath-3"
```

### Shortening the two network periods

[Seven-net20](net20.sha256) on a7b9046ef7 changes only net_pd
and net_virt reservations from 1000/100000 to 200/20000 µs.
The receiver printed both changed bindings and five unchanged
service bindings in the first two trials. The interval from
driver delivery to queue publication reached 346397 and 346784 µs.
[Trial 1](net20-1/result.json) took 5.304597 s to respond and
[trial 2](net20-2/result.json) took 4.822340 s.

[Trial 3](net20-3/result.json) failed before receiver creation.
The Linux 5.18 Buildroot console reported error -26 on /init,
/sbin/init and /bin/sh and panicked. No transfer or callback occurred.
The harness timed out waiting for a shell and removed its scratch
directory with zero child processes remaining. This incomplete
series cannot qualify. Keep its two successful transfers separate
from any follow-up with a different kernel command line.

The [ring regression gate](ringgate.txt) passed 45 board checks on
a9bb0ea0f1 with [this overlay](ringgate.sha256).

[Network scheduling regression gate](netgate.txt) passed 45 board
checks on a7b9046ef7 with [the recorded inputs](netgate.sha256).

### Buildroot startup control

Base 2e4a507ef3 plus [these files](sync475.sha256). The Buildroot
profile (including alias linux) now requests synchronous unpacking
with [initramfs_async=0](https://www.kernel.org/doc/html/next/admin-guide/kernel-parameters.html).
Kernel and initrd pins are unchanged. The generated DTB pin changed.
Rebuild images that use this profile. The [decoded DTB difference](buildroot-bootargs.diff)
contains only the chosen boot arguments. This experiment cannot
establish the cause of the intermittent /init failure. A host test
replays the recorded panic through the profile rejection check.

Run with the same SDK, lockfile and service dependencies as above.
Keep independent clones for the board suite and transfer series.
The host also ran the separate soak. Measurements include contention.

```sh
cargo test --locked --offline -p xtask
make test-host policy-check test-guest-scheduling-host
cargo xtask fetch-guest --profile buildroot.toml
export AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20
AOS_FP_TARGET_SCAN=repair timeout -k 15 530 make qualification-live-migration
```

Repeat with fresh evidence directories until three attempts and a
shortened context retry, up to six attempts. Stop on functional failure.
Check the measured guest command line before starting the workload.
Reject a mixed series with historical trials lacking that measurement.

### Synchronous startup results

[Three consecutive transfers](sync475-series.json) on seven-net20,
with a shortened context retry in trial 1. Each trial transferred
the guest workload and storage, repaired all 512 MiB after injected
damage, and observed all 4096 pages advancing with zero backwards
clock samples at finish. No trial establishes a worst-case bound.

|Trial|Transfer (s)|Stop through dispatch upper bound (s)|Rescue capture (s)|Repair (s)|Application (s)|
|---|---:|---:|---:|---:|---:|
|[1](sync475-1/result.json)|20.813296|3.535397|0.471278|0.768506|4.392032|
|[2](sync475-2/result.json)|23.979839|3.978994|0.475284|0.808009|4.863690|
|[3](sync475-3/result.json)|22.261492|3.513995|0.490932|0.769110|4.484169|

Capture overlaps the final sweep. Repair includes the fence checks
and fresh validation. Application delay includes more than the final
stop interval. The smallest application margin was 136310 µs. Other
profiles above missed the deadline. Timing variation prevents attributing
the change to the boot argument. This is a single-host emulation result.
It covers neither physical fencing nor cross-ISA handoff.

```sh
d=docs/qualification/dec24/live-repair
make qualification-check-live-migration FP_RUNS="$d/sync475-1 $d/sync475-2 $d/sync475-3"
```

### Damage refusal and regression checks

With the same profile and environment run each command separately.
Each must return Make exit 2 with a final receiver RAM mismatch.

```sh
AOS_FP_TARGET_SCAN=repair-bad timeout -k 15 530 make qualification-live-migration
AOS_FP_TARGET_SCAN=repair-repeat timeout -k 15 530 make qualification-live-migration
AOS_FP_TARGET_SCAN=planned-parallel-damage timeout -k 15 530 make qualification-live-migration
```

The [corrupt rescue](sync475-repair-bad/events.jsonl),
[second mismatch](sync475-repair-repeat/events.jsonl) and
[unprotected damage](sync475-planned-parallel-damage/events.jsonl)
runs each ended in receiver-scan-rejected with staged-1 retained and
the receiver reaped. No commit, grant or dispatch event occurred.
All six runs removed scratch and left zero children.

[45 board checks](syncgate.txt) passed with [these inputs](syncgate.sha256).
A separate clean checkout of af817bd9d1 passed cargo test --locked
--offline -p xtask (383 main tests passed, one ignored, 11 live replay
tests passed), make test-host and policy-check. Comparing all JSON in
the combined log also collected unrelated host tests. Running the series
command alone reproduced the archived JSON byte for byte.
