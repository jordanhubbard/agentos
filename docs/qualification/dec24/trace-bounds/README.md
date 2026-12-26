# How much of direct p99 could publication explain?

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Bounds](ipc.json) · [Verifier](../../../../xtask/src/qualification/trace_bounds.rs)

## Reading a paired campaign

Paired and adjacent campaigns write ipc.json alongside timings.json,
images.json and authority.json. Each row is bound to the same bounded
log read by boot number and SHA-256. An unavailable measurement has a
null direct field. Check timings.json for the failure. The campaign
now requires both validated phase ranks on all 30 boots, including
offline qualification. Older peak-only records remain measurable.
Their missing phase evidence prevents a passing qualification result.

The two observed IPC intervals belong to the largest and second
largest **total** traced calls, with earlier generations winning ties.
They need not be the largest IPC intervals. To bound IPC p99 among
100 traced calls, keep those two values and replace the other 98
intervals with zero for the lower bound and their respective call
totals for the upper bound. Take the second largest value in each
case. Increasing any input cannot reduce that order statistic.

Both bounds are compared with the unmodified plain total p99, in
62.5 MHz guest ticks. The comparison uses integer products.

* **at_or_above_limit** means even the lower bound reaches 110% of
  plain p99. Removing all post-return work while holding the observed
  IPC intervals fixed would still miss the strict latency limit.
* **below_limit** means the upper bound is strictly below the cutoff.
  This alone cannot qualify the actual end-to-end measurement.
* **indeterminate** means the observed ranks permit either outcome.

The report does not adjust the denominator or subtract waits. These
intervals include scheduling and emulator delays. Earlier trace work
can affect later IPC. The results cannot predict timing after a code
change or establish a CPU time distribution.

## Replay

The [original 30 boots](../trace-cutoff/bound/series) produced 27
complete pairs of sample sets. Boots 27–29 exceeded the deadline.
The [replay](replay.log) still [failed](result.json). Timings matched
offline.json byte for byte, and images.json and authority.json matched
their originals. The six direct p99 misses break down as follows.

|Boot|Plain p99|IPC lower|IPC upper|Traced p99|
|---|---:|---:|---:|---:|
|3|180013|2878154|2878154|2878449|
|6|30261|3439|2836261|2847329|
|8|147309|2817736|2817736|2818000|
|10|31299|2873187|2873187|2873537|
|21|95888|2724948|2724948|2725268|
|26|38199|2901467|2901467|2901736|

For five of the misses the bounds coincide above the target. Boot 6
is indeterminate. The other 21 complete boots have upper bounds below
the cutoff. In a separate [cross-check](observed.jsonl) all six p99s
from [previous full IPC recordings](../trace-rerun/phases) fell inside
their inferred intervals. Columns are mode, boot, lower bound, measured
IPC p99 and upper bound. These six diagnostics are outside qualification.

### Reproduce the offline report

Use [the qualification environment](../trace-paired/README.md#procedures)
and the [pinned lock](../trace-capacity/qualification.lock) as Cargo.lock.
Run from the repository root. The original failures are intentional
inputs. The replay must return nonzero and name the incomplete series.
The evidence directory printed by the command contains the four reports.

```sh
set -eu
archive=docs/qualification/dec24/trace-cutoff/bound/series
export AOS_TRACE_REPLAY="$(mktemp -d)"
for i in $(seq 1 30); do
    gzip -dc "$archive/$i.log.gz" >"$AOS_TRACE_REPLAY/$i.log"
    cp "$archive/$i.rc" "$AOS_TRACE_REPLAY/"
done
make -f mk/qualification.mk qualification-trace-paired
```

Unset AOS_TRACE_REPLAY before launching fresh workloads. Run
`cargo test --locked --offline -p xtask --lib trace_series::bounds`
for the cutoff, crossed generation, legacy report and threshold tests.
`cargo test --locked --offline -p xtask --lib direct_ipc_floor -- --nocapture`
prints both exact and inferred IPC p99 data for the full recordings.

## Full-width register IPC and short writes

The [two-ended register trial](../trace-reply/README.md) met all cost
limits on two of three boots. Keep its service and requester, and test
an inline contiguous append for short events. The first 16 bytes use
a fixed inline copy, the rest a bounded loop for lengths below 32.
The existing writer still handles wrapping and shortage. The [ring
tests](ring.log) cover exact bytes, wrap, invalid cursors and loss.
The extra lab marker follows the measured requests. Release rejects
the diagnostic profile. No elapsed interval was reduced by subtracting
the IPC estimates.

Use 9e80ba087c [inputs](pilot-base.gz) in a private checkout with
the same setup as above. Run on Arm virt, Cortex-A57 TCG, QEMU 10.2.1,
SDK v0.8.0. Compilation and unrelated host checks could overlap.
The [guest counter measurements](data.jsonl) use 62.5 MHz.

```sh
set -eu
ulimit -c 0
unset AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_PAIRED AOS_TRACE_BATCH AOS_SCHED_PROBE AOS_SCHED_OUT
p=docs/qualification/dec24
git apply "$p/trace-reply/service.patch"
git apply "$p/trace-reply/requester.patch"
git apply "$p/trace-median/short.patch"
sed -i 's/lab full register reply/lab inline register reply/' tests/child-spawn/parent_pd.c
make test-log-ring-host CC=clang
for i in 1 2 3; do
    timeout -k 20 540 taskset -c 8-11 make test-trace-paired QEMU_TEST_TIMEOUT=300 >"inline-$i.log" 2>&1
done
```

Median rate loss / p99 increase in percent by boot.

|Boot|Individual|Batch|Combined|
|---|---:|---:|---:|
|[inline-1](inline-1.log.gz)|16.89 / 1453.27|1.40 / -0.24|1.35 / -0.22|
|[inline-2](inline-2.log.gz)|4.34 / 6.86|48.81 / -1.74|48.40 / -1.71|
|[inline-3](inline-3.log.gz)|36.79 / 0.93|0.72 / 0.62|0.73 / 19.78|

All three boots passed the protocol and one-second deadline. None
met all cost limits. The first boot's traced IPC p99 is pinned at
2,802,916 ticks, compared with 2,803,066 total traced ticks and
180,462 plain ticks. The second missed batch and combined throughput.
The third missed individual throughput and combined p99. Leave the
producer and service unchanged. These trials do not advance to a new
30-boot campaign.

The [pilot ranges](pilots.json) also cover the preceding six related
profiles on their own images. Run
`cargo test --locked --offline -p xtask --lib paired_serial_variants`
to replay the 21 captures and compare all bounds, lab identities,
timing rows and release exclusions. No pooling across profiles.

[Initial host](host.log.gz) and [xtask](xtask.log.gz) checks passed
on the [verifier sources](host.gz). After adding the extra pilot
replay, [make test-host](final-host.log.gz) and [full xtask](final-xtask.log.gz)
passed on the [final sources](final-host.gz), with 502 Rust tests
passing and 10 ignored. These are host verifier changes. No new
production OS gate or hardware qualification is claimed.
