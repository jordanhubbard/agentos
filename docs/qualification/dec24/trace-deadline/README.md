# Diagnosing paired trace deadlines

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#paired-trace-deadline-breakdown-492) ·
[Earlier failed boots](../trace-icount/README.md#ordinary-30-boot-campaign)

## Failure contract

An individual publication and the next traced batch share a wake.
The one-second deadline spans the entire interval, including the
untraced control in between. Counting the collector's last printed
record cannot locate a delay. The [requester](../../../../tests/child-spawn/parent_pd.c)
now uses existing sample values and the measured drain interval to
print a [five-field record](../../../../kernel/agentos-root-task/include/contracts/child_spawn_contract.h)
when it has already exceeded the limit. No extra clock reads, mappings,
wakeups or success-path output. The new code can affect image layout.

```text
peer-expired generation direct control batch total
```

All durations are elapsed guest ticks at 62.5 MHz. The traced direct
call includes validation and publication. The control is a plain
individual request for odd generations and a plain 64-call batch for
even generations. The traced batch includes its 64 calls, append,
notification and drain wait. Subtract batch from total for elapsed
time before the traced batch. Subtract the two earlier segments
from that remainder to find the transition time, which includes
bookkeeping, setup and any suspension between segments. The data
cannot distinguish service execution from suspension within a segment.

The [reader](../../../../xtask/src/qualification/trace_series.rs) checks
the fatal verdict against the serial failure. Attribution also requires
a unique preceding row, ordered visible peer messages, valid generation
and consistent elapsed times. Impossible sums, overflow, contradictory
verdicts or duplicate reports suppress attribution. The boot still
fails. Older logs without the breakdown retain peer-count diagnostics.
A passing log containing the expiry marker is rejected. This is
best-effort failure reporting over the existing serial service. A
failure of that service may also prevent reporting.

## Injected deadline failures

|Pilot|Generation|Direct|Control|Transition|Batch with drain|Total|
|---|---:|---:|---:|---:|---:|---:|
|[Before batch](gap.log.gz)|1|18048|4525|62681149|6288314|68992036|
|[Inside batch](batch.log.gz)|2|19619|18871746|355|72176832|91068552|

Both private builds deliberately yielded for at least 62500000 ticks.
Both exited 2. The guest emitted the expiry row and fatal marker, and
the host failed the board. The first pause appears in the transition
and the second in the batch. Neither result qualifies normal timing.

Use the [Linux lab](../../runbook.md) with SDK 0.8.0 and QEMU 10.2.1,
one Arm virt Cortex-A57 TCG vCPU and a disposable checkout. The two
injections used the [initial inputs](inj.gz) with the new C code
before the reader update. Apply each patch independently.

```sh
set -eu
p=docs/qualification/dec24/trace-deadline
unset AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_REPLAY AOS_TRACE_ICOUNT
for variant in gap batch
do
    git apply "$p/$variant.patch"
    rc=0
    timeout -k 20 540 taskset -c 28-31 make test-trace-paired QEMU_TEST_TIMEOUT=300 >"$variant.log" 2>&1 || rc=$?
    git apply -R "$p/$variant.patch"
    test "$rc" = 2
    grep '^peer-expired ' "$variant.log"
    grep '^FAIL .*paired trace drain deadline' "$variant.log"
done
cargo test --locked --offline -p xtask --lib expired_segments_match_injected_pause
timeout -k 30 14460 taskset -c 28-31 make qualification-trace-paired
```

## Ordinary 30-boot campaign

The [normal image](live.image) with failure reporting ran on the
ordinary QEMU clock and original producer. No injected waits or
instruction-counting option. The gate ran concurrently on another
CPU set. [Timing](series/timings.json) and [authority](series/authority.json)
show 27 functional, scheduled and authority passes. Of 30 boots, 12
met the direct cost limits, 18 the batch limits, 15 the combined limits
and **7 all three**. The series failed.

All three natural timeouts occurred on even generations. Every control
below is a plain 64-call batch. Durations in ms use 62500 ticks per ms.

|Boot|Generation|Traced direct|Control|Transitions|Traced batch with drain|Total|
|---|---:|---:|---:|---:|---:|---:|
|[13](series/13.log.gz)|96|47.531|299.127|0.018|753.970|1100.646|
|[16](series/16.log.gz)|2|2.525|253.168|0.009|800.055|1055.757|
|[18](series/18.log.gz)|80|0.437|850.638|0.011|455.185|1306.271|

Each measured total minus control was under one second. That subtraction
cannot qualify the original latency or predict what would happen if the
control moved. Changing order can also change scheduling. The
[earlier adjacent workload](../trace-adjacent/README.md) tested another
order. The batch with drain still took up to 800.055 ms in these
timeouts. Reducing the cost of appending the individual record alone
is unlikely to address that delay.

[Live](live.log) and [offline](offline.log) both exited 2. The
[offline timing report](series/offline.json) matched live with only
the replay flag changed. Authority reports matched byte for byte.

```sh
set -eu
p=docs/qualification/dec24/trace-deadline
out=$(mktemp -d)
for i in $(seq 1 30)
do
    gzip -dc "$p/series/$i.log.gz" >"$out/$i.log"
    cp "$p/series/$i.rc" "$out/"
done
rc=0
AOS_TRACE_REPLAY="$out" make qualification-trace-paired >"$out/replay" 2>&1 || rc=$?
test "$rc" = 2
run=$(sed -n 's/^Qualification evidence: //p' "$out/replay")
cmp "$run/timings.json" "$p/series/offline.json"
cmp "$run/authority.json" "$p/series/authority.json"
```

The [host suite](host.log.gz), [Rust tests](xtask.log.gz) and
[standard gate](gate.log.gz) exited zero. Rust had 481 passes and
10 ignored tests. The gate had 47 QEMU board passes. RemoteOS SDL
was absent. The selected source manifests for the [host](checks.gz),
[gate](gate.gz) and [campaign](series.gz) matched.
