# Serial periods of 97 and 100 ms with a 25 ms requester

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [UTC order](order) · [Lab](base) ·
[Reader parent](reader) · [Toolchain and CPU topology](versions)

## Experiment

The [100 ms pilot](../trace-long-serial/) met the median targets
but missed batch and combined p99 on all three boots. Test whether
choosing a serial period without an integer ratio to the requester
reduces tail cost. The [97 ms patch](offset.patch.gz) changes the
serial budget with its period to keep utilization constant. This
cannot separate the effects of budget size and period. MCS refills
depend on execution history. A numerical period ratio does not
establish the actual phase of a refill or the cause of a delay.

| Profile | Requester, µs | Serial, µs | Collector, µs |
|---|---:|---:|---:|
| stock | 2000/50000 | 2000/50000 | 2000/50000 |
| longserial | 1000/25000 | 4000/100000 | 2000/50000 |
| offset | 1000/25000 | 3880/97000 | 2000/50000 |

Active 4% contexts with priorities 150/225/235, 56 extra refills and
flags zero. Each paired boot runs 100 alternating generations at
pool exhaustion on one Arm virt TCG vCPU. Each arm makes one direct
STATUS call and a batch of 64 calls, including four denials. One
notification covers both records. The one-second deadline includes
the traced direct call through drain. The 62.5 MHz guest counter
includes guest scheduling and emulator delays.

## Reproduce

Use the [lab procedure](../trace-asymmetric/#reproduction) at the
recorded lab commit. From the [order](order), use the patch above for
offset and rx, the [previous patch](../trace-long-serial/longserial.patch.gz)
for longserial and clean source for stock and restored. Reverse the
active patch before the next build. Capture all three files per boot
as in [paired](paired/). Use this reader checkout for replay, with
SCHED_WORK unset for archived inputs or set to the parent of a fresh
paired directory. The prior campaign archives remain under docs.

```sh
make GUEST_OS=none qualification-trace-offset-replay
make GUEST_OS=none qualification-trace-offset-screen
make GUEST_OS=none qualification-trace-long-serial-replay qualification-trace-phase-replay qualification-trace-asymmetric-replay qualification-trace-asym-drain-replay qualification-trace-short-pair-replay qualification-trace-serial-period-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Reused controls

The earlier reader accepted an old stock observation as a new one.
Copy ../trace-long-serial/paired into a temporary SCHED_WORK and
replace stock-1.log.gz, stock-1.sha256 and stock-1.rc there with
their namesakes from ../trace-asymmetric/paired. Running the long
serial replay [succeeded](cross-before.gz) before the correction
and [failed on repeated timings](cross-after.gz) afterward.
The [original archive](clean-long.gz) still passed.

The shared reader seeds its uniqueness check with six prior stock
observations from trace-asymmetric and trace-asym-drain. The offset
comparison also excludes four stock observations and three longserial
observations from trace-long-serial. None enters the cost calculation.
The [regression](partial.gz) challenges exact reuse and reuse of
whole measurement columns after altering one value. This detects
specific prior measurements. It cannot authenticate an archive or
detect every fabricated measurement.

## Measurements

For each scope, median rate loss / p99 latency increase in percent.
Negative favors tracing relative to the same boot's untraced arm.
Require strict <5 / <10 before rounding for all three scopes in all
three candidate boots. The last two columns are milliseconds. The
batch p99 pair shows absolute untraced / traced times.

| Boot | Direct | Batch | Combined | Max drain | Batch p99 |
|---|---:|---:|---:|---:|---:|
| stock-1 | 2.90 / −85.40 | −419.26 / 50.36 | −398.77 / 50.29 | 298.52 | 99.64 / 149.81 |
| stock-2 | −0.84 / −64.29 | 3.42 / 0.35 | 4.03 / 0.35 | 306.45 | 197.11 / 197.80 |
| stock-3 | 2.23 / −50.54 | 1.65 / 1.58 | 1.78 / 1.89 | 451.44 | 200.07 / 203.23 |
| longserial-1 | −0.57 / 2.19 | 1.34 / −3.20 | 1.26 / −3.19 | 325.46 | 282.16 / 273.14 |
| longserial-2 | −13.93 / 6.23 | 0.79 / 17.82 | −3.75 / 11.70 | 501.93 | 275.26 / 324.30 |
| longserial-3 | 0.67 / −15.26 | 8.34 / −0.97 | 9.99 / 0.30 | 570.84 | 310.66 / 307.64 |
| offset-1 | 7.52 / −83.41 | 1.55 / −24.20 | 1.98 / −24.20 | 376.55 | 298.30 / 226.12 |
| offset-2 | −0.65 / 9.27 | 0.96 / −30.88 | 1.01 / −36.02 | 428.55 | 253.35 / 175.11 |
| offset-3 | 3.39 / 9.68 | 3.01 / 10.86 | 3.87 / 10.89 | 524.26 | 226.82 / 251.45 |

Offset-1 missed direct median. Offset-3 missed batch and combined p99.
Only offset-2 passed all six checks. Every offset untraced batch p99
exceeded every stock untraced batch p99. In offset-1 the traced p99
exceeded all three stock traced p99s even though the within-boot change
was −24.20%. Stock-1 genuinely had an unusual ratio of medians
(2732485 untraced ticks to 526231.5 traced ticks), with worse traced
p99. Relative cost alone cannot establish lower absolute latency.
Keep the production schedule. No 30-boot campaign or promotion.

## Timing differences

SERIAL_OFFSETS in [replay](replay.gz) groups each within-generation
difference by sign and distance from positive multiples of 25, 97 and
100 ms. Each array index is a bit mask in that order with an inclusive
one millisecond tolerance. For example, 100 ms matches 25 and 100
(index 5), and 776 ms matches 25 and 97 (index 3). Zero differences
are separate. IPC covers only the direct STATUS. Differences are elapsed
intervals, without scheduler timestamps or proof of budget exhaustion.

Across 300 offset batch differences, zero fell within 1 ms of a
positive multiple of 97 ms. 48 fell within 1 ms of a multiple of
25 ms, including four also near a multiple of 100 ms. These measurements
give little support to a simple fixed 97 ms penalty.

In offset-1 the direct median was still within limits at IPC return.
DIRECT_BUDGET permits only eight ticks of uniform additional cost
with those IPC ranks fixed. The observed post-return medians were
102.5 and 94 ticks by execution order. In offset-3, BATCH_SAVINGS
requires a uniform reduction of 126478 ticks (2.024 ms) per traced
batch to meet both batch and combined limits with other measurements
fixed. Neither counterfactual predicts a changed schedule.

## Validation

All eleven [launches](paired/) returned zero. RX exercised overflow
and recovery. The restored image matched stock and the lab was clean.
[Replay](replay.gz) accepted the protocols. The [cost screen](screen.gz)
returned Make status 2 as required. Stock passed two boots, each
alternative one. [Six prior replays](regression.gz) and [host checks](host.gz)
passed, including 686 focused tests with 175 ignored. The target patch
is confined to the experiment. No new OS gate or physical claim.

To reproduce negative tests, copy paired/ to a fresh SCHED_WORK for
each case and run the offset replay. Replace all three files for a
named boot except when changing only a schedule line. Initial runs
preceded restoration. The linked repeats used complete directories.
All rejected the changed input before reaching restoration.

* [Older control](old-control-final.gz) substitutes longserial-2 from
  ../trace-long-serial/paired under the same name.
* [Different image](relabel-final.gz) copies longserial-1 as offset-1.
* [Wrong period](bad-period-final.gz) replaces 3880/97000 with 3880/97001
  in the offset-1 log and recompresses it.
* [Duplicate](duplicate-final.gz) copies offset-1 as offset-2.
