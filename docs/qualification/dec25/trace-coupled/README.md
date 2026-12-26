# Limiting refills on both sides of serial IPC

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
See [schedule criteria](criteria.txt) and [observer criteria](probe-criteria.txt).
These are private QEMU experiments against 13fda117. The production schedule
and the six cost limits are unchanged.

## Instrumented batch diagnostics

Run `make qualification-trace-coupled-replay` to check the six archived
boots. The host reader validates the schedule receipt, ordered samples,
reported costs, first budget decisions, retries and 1,200 complete guest
window sums. It rejects missing rows, changed call indices, changed ticks
and a requester-only schedule substituted for the coupled schedule.
The archive includes the [replay output](replay.log.gz).

The [observer](../trace-batch-budget/README.md#what-the-observer-measures)
groups consecutive intervals in blocks of 16 ending at accepted ReplyRecv
comparisons. The first interval starts at the guest batch start. The
separate trailer contributes to reconciliation only. These boundaries
differ from the [guest samples](../trace-reservations/README.md).
Each row covers 1,200 groups from three QEMU launches. Long means at
least 25 ms. Dominant means one interval accounts for at least 90% of
the group. The last column classifies each long group by the largest
phase of its longest interval, resolving ties in execution order.

|Extra refills and tracing|Long groups|With a long interval|With multiple|Dominant among long|Gap / Call retries / middle / ReplyRecv retries|
|---|---:|---:|---:|---:|---|
|56/56/56 off|240|240|15|214|36 / 188 / 3 / 13|
|56/56/56 on|238|238|5|222|33 / 200 / 2 / 3|
|0/0/56 off|272|272|5|267|29 / 188 / 18 / 37|
|0/0/56 on|257|257|3|254|44 / 194 / 5 / 14|

All 1,007 long groups contained a long interval. Requester retries
accounted for the largest phase in 388 versus 382 groups, while serial
retries rose from 16 to 51. Simultaneously restricting both endpoints
did not eliminate the waits. These intervals include time off CPU, host
delays and observer overhead. The privileged plugin can inspect the VM.
Keep it outside tenant access and exclude these timings from qualification.

## Reproduction

Use disposable copies of 13fda117 with the [pinned kernel, QEMU 10.2.1,
header and Arm setup](../trace-batch-budget/README.md#reproduction).
Use one Cortex-A57 TCG CPU. Set PROOF to this directory and SCHED_WORK
to an absolute private directory containing qemu-plugin.h. Export both
and SEL4_SDK. For each ordinary profile apply its compressed patch once
to a clean copy. Repeat in three rounds, alternating 2 then 3 ms budgets
and zero then one extra refill within each period. All three roles retain
a nominal 4% share each, priorities 150/225/235 and full pool pressure.
For example, the first run uses

```sh
gzip -dc "$PROOF/2-0.patch.gz" | patch -p1
timeout -k 15 540 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

For the separate observer runs, start from clean copies for current
and coupled. Apply only 2-0.patch.gz to coupled before the markers.
Run the following with a distinct ID for each launch, current-1 through
current-3 then coupled-1 through coupled-3. The experiments ran on the
same host concurrently on separate CPU sets.

```sh
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/../trace-batch-budget/probe.c"
patch -p1 < "$PROOF/../trace-batch-budget/markers.patch"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
export AOS_SCHED_OUT="$SCHED_WORK/$ID.csv"
timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

Capture combined output as ID.log and status as ID.rc. Compress logs and
CSVs with gzip -n. Markers and schedules are applied once per clean tree.

## Ordinary pilots

The file prefix is budget in ms, extra refills per endpoint, then round.
The 2 ms budget uses a 50 ms period, the 3 ms budget a 75 ms period.
Each cost cell lists median rate loss and p99 latency increase as
percentages. Negative indicates improvement. Both must be strictly
below 5% and 10% respectively in all three columns on the same boot.
Verdicts use unrounded samples. The one-second deadline is independent.

|Boot|Direct|Batch|Combined|All costs|
|---|---:|---:|---:|---|
|2-0-1|7.05 / 13696.93|0.57 / 21.86|0.59 / 21.73|no|
|2-0-2|0.67 / 29.91|0.67 / -0.48|0.68 / -0.44|no|
|2-0-3|20.58 / -0.18|-0.77 / 0.99|-0.73 / 0.93|no|
|2-1-1|5.83 / 0.6|2.24 / 4.32|4.73 / 4.28|no|
|2-1-2|15.13 / 0.03|0.87 / 2.24|1.13 / 14.26|no|
|2-1-3|-10.92 / -0.17|10.09 / 0.49|20.88 / 1.94|no|
|3-0-1|5.49 / 19432.04|0.3 / 1.84|0.29 / 1.83|no|
|3-0-2|-4.97 / 0.38|1.5 / 1.14|1.47 / 1.13|yes|
|3-0-3|12.27 / 0.26|1.55 / 24.59|1.49 / 24.64|no|
|3-1-1|3.38 / -0.1|0.66 / -0.97|0.67 / -0.9|yes|
|3-1-2|7.69 / -99.11|2.32 / -0.29|2.1 / -0.33|no|
|3-1-3|9.97 / 1355.56|0.39 / -18.09|0.4 / -18.06|no|

All 12 launches passed the paired protocol and deadline checks. The
image digests were stable within each profile. Two passed all costs,
nine missed direct costs and one passed direct but missed batch and
combined throughput. No profile passed all three repeats. Keep the
existing schedule and the 30-boot acceptance requirement.

Host checks on the synchronized local tree passed with
`cargo fmt --check -p xtask`, [make test-host](host.log.gz) and
[cargo test --locked --offline -p xtask](xtask.log.gz) including the
new replay. Ignored tests remain excluded. No system gate was run for
this test-only change. These pilots establish no hardware or release
qualification.
