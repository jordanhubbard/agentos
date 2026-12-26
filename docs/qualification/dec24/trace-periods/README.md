# Active serial periods under paired pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Environment](environment.txt) ·
[Source manifest](base.gz) · [Replay](../../../../xtask/src/qualification/trace_periods.rs)

## Question and method

[Direct IPC bounds](../trace-bounds/README.md) put five previous p99
misses above the limit before considering the publication cost. Earlier
[serial-only experiments](../trace-asym/README.md) changed the available
burst size substantially. Here the serial reservation changes by only
2% in either direction. This tests whether unequal nominal periods help
while retaining nearly the same burst size. A reservation period is
not a guarantee of periodic execution. The observations cannot establish
a phase relationship between scheduling contexts.

|Serial reservation|Requester and collector, each|Policy|
|---|---|---|
|[1,960 µs per 49 ms](49.patch)|2,000 µs per 50 ms|Lab|
|2,000 µs per 50 ms|2,000 µs per 50 ms|Ordinary control|
|[2,040 µs per 51 ms](51.patch)|2,000 µs per 50 ms|Lab|

All three roles retain a nominal 4% share each, 56 extra refill slots,
priorities 150/225/235 and active contexts. The two patches select only
the serial service in the root pressure path. The variants require
the exact selected budget and period after binding before printing the
schedule receipt. A private launcher checks the corresponding text.
The ordinary verifier rejects either lab receipt. These are successful
configuration and binding observations, without independent kernel
state readback.

The runs use one Arm virt Cortex-A57 vCPU with QEMU TCG and release SDK
v0.8.0. Three rounds rotate the order of the periods. Each profile runs
once at each position. Profiles share a private build directory and
CPU affinity, with no concurrent pressure launches in this experiment.
Other host tasks could still run. The application, eight-word IPC,
endpoint authority, ring, 60-chunk exhaustion test, 64 status outcomes,
one-second ceiling and guest clock are unchanged.

## Observations

[Unrounded timings](data.jsonl) record median rate loss and p99 increase
relative to each boot's own untraced samples. Cells give loss / increase
in percent. Comparisons use strict 5% and 10% limits on each mode. A
name gives the serial period in milliseconds followed by round number.

|Run|Individual|Batch|Combined|
|---|---:|---:|---:|
|[50-1](50-1.log.gz)|7.87 / 1285.41|4.54 / 23.14|4.54 / 23.10|
|[49-1](49-1.log.gz)|5.91 / -0.73|1.38 / -0.22|1.28 / -29.20|
|[51-1](51-1.log.gz)|11.51 / 53.82|30.20 / 38.04|30.12 / 38.46|
|[49-2](49-2.log.gz)|5.70 / 11467.93|-30.89 / -14.33|-30.60 / -14.35|
|[51-2](51-2.log.gz)|7.12 / 172.50|-1.05 / 52.56|0.77 / 52.34|
|[50-2](50-2.log.gz)|2.32 / -12.93|0.81 / 41.36|0.74 / 41.38|
|[51-3](51-3.log.gz)|5.36 / -94.76|6.29 / 24.56|5.80 / 24.60|
|[50-3](50-3.log.gz)|-3.29 / 14.25|36.17 / 191.85|32.53 / 191.78|
|[49-3](49-3.log.gz)|-1.92 / -97.24|0.39 / 1.26|-0.01 / 1.30|

All nine boots met the protocol checks and the one-second deadline.
Only 49-3 met every cost limit. The 49 ms profile passed batch and
combined checks on every boot, but its first two individual rate losses
exceeded 5%. In 49-2, the traced individual p99 was 2,125,955 ticks
against 18,378 plain ticks. The [IPC bounds](../trace-bounds/README.md)
coincide at 2,125,778 ticks. Removing publication at fixed IPC times
could not have resolved that miss.

## Full-width register follow-up

Because the 49 ms profile passed all three batch comparisons, we also
tested it with the [previous register path](../trace-reply/README.md),
which passed all individual limits twice on its original three boots.
A second set of controls uses the same register path at 50 ms. These
are **separate** images and observations. The requester tests parity
with the ordinary eight-word interface for an admitted and denied
status call after the timed work. Both endpoint labels must occur and
the 49 ms receipt must still follow the schedule binding. Neither
register profile can qualify as an ordinary image.

[Register timings](registers.jsonl) use the same units. The rate
loss calculation is 100 × (1 − plain median / traced median).
Negative numbers can exceed 100% in magnitude when the plain median
is more than twice the traced median. Scheduling is included in both.

|Run|Individual|Batch|Combined|
|---|---:|---:|---:|
|[reg49-1](reg49-1.log.gz)|2.70 / -84.26|-126.39 / -0.22|-127.21 / -38.58|
|[reg50-1](reg50-1.log.gz)|5.67 / -5.60|-8.45 / 3.10|-10.26 / 3.15|
|[reg50-2](reg50-2.log.gz)|-6.91 / -32.61|-39.50 / -0.09|-0.86 / -0.05|
|[reg49-2](reg49-2.log.gz)|1.66 / -96.33|28.33 / 84.72|14.64 / 84.08|
|[reg49-3](reg49-3.log.gz)|3.37 / 12638.20|-1.48 / 47.97|0.91 / 47.91|
|[reg50-3](reg50-3.log.gz)|2.73 / 871.03|-5.19 / 5.86|-5.21 / 5.83|

The two register profiles each met all costs once in three attempts.
Both missed direct p99 in round three. With IPC intervals fixed,
the inferred IPC p99 alone reached 2,679,285 ticks on reg49-3 and
1,415,829 ticks on reg50-3, enough to exceed both limits. The 50 ms
register control met the batch and combined limits on every boot.
The 49 ms register profile missed both in rounds two and three.
Changing the period did not establish a reproducible improvement.

The [summary](summary.json) records execution position, direct IPC
bounds and counts of long observations for each boot. The first array
in long_pairs covers individual calls, the second covers batches. Each
counts neither, plain only, traced only and both taking at least 25 ms
(1,562,500 guest ticks). This is a common diagnostic threshold across
profiles, independent of the cost limits. In every boot the individual
both count was zero. Two adjacent individual requests need not encounter
the same wait, even with the same slot and alternating order. The counts
cannot establish which scheduling context waited. Do not subtract one
call's timing from another to remove scheduler costs.

Keep the 50 ms active service unchanged. No variant passed all limits
three times, so none advances to the separate 30-boot campaign.

## Reproduce

Use one clean disposable checkout of c453e456d3, the [paired
environment](../trace-paired/README.md#procedures) and the
[qualification lockfile](../trace-capacity/qualification.lock) as
Cargo.lock. Set PROOF to this evidence directory and OUT to a new
private output directory. No host scheduler settings need to change.

```sh
set -eu
ulimit -c 0
unset AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_BATCH AOS_SCHED_OUT AOS_SCHED_PROBE AOS_TRACE_PAIRED
mkdir "$OUT"
for name in 50-1 49-1 51-1 49-2 51-2 50-2 51-3 50-3 49-3; do
    ms=${name%-*}
    if test "$ms" != 50; then git apply "$PROOF/$ms.patch"; fi
    rc=0
    timeout -k 20 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$OUT/$name.log" 2>&1 || rc=$?
    echo "$rc" >"$OUT/$name.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$OUT/$name.sha256"
    if test "$ms" != 50; then git apply -R "$PROOF/$ms.patch"; fi
done
```

Each archived launch has a compressed Make log, exit status and image
digest. The [replay](../../../../xtask/src/qualification/trace_periods.rs)
compares those digests with launch receipts, requires the same loader
and board image within a profile, rejects duplicated timing sequences
and recalculates the reported metrics from each serial stream. It
checks the full control receipt, verifies the variant receipts separately
and exercises missing, misplaced or conflicting information.
Run `cargo test --locked --offline -p xtask --lib trace_series::calls::periods`
on the new revision to check these archived results.

For the six follow-up runs, start from the restored clean checkout.
Apply `git apply "$PROOF/../trace-reply/service.patch"` followed by
`git apply "$PROOF/../trace-reply/requester.patch"`. Repeat the loop
using names reg49-1 reg50-1 reg50-2 reg49-2 reg49-3 reg50-3,
with `ms=${name#reg}` then `ms=${ms%-*}`. The conditional 49.patch
still applies to the root and contract. Keep the same timing and CPU
settings. Use a fresh output directory.

[Initial host](host.log.gz) and [xtask](xtask.log.gz) checks passed
on the [nine-boot replay sources](host.gz). After extending the test
to all 15 boots, [make test-host](final-host.log.gz) and
[cargo test --locked --offline -p xtask](final-xtask.log.gz) passed
on the [final sources](final-host.gz). Both Rust runs passed 504
tests with 10 ignored. These are host test changes and disposable
emulator experiments. No new production gate or hardware claim.
