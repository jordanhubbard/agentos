# Arm serial batch timing and matched reservation periods

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492).
Baseline 9f1837e7. Linux, QEMU 10.2.1, one Arm virt TCG vCPU with
Microkit 2.3.1-agentos-e60776ac-cr2. The host was shared. No physical
timing, causality or production schedule change follows.

## Measuring the four groups

Run each command three times on the updated revision.

    taskset -c 0,2,4,6 make -j4 test-trace-slices QEMU_TEST_TIMEOUT=300
    taskset -c 24-27 make -j4 test-trace-slices QEMU_TEST_TIMEOUT=300

The [contract](../../../../kernel/agentos-root-task/include/contracts/child_spawn_contract.h)
defines a separate lab image. The [requester](../../../../tests/child-spawn/parent_pd.c)
records the 62.5 MHz guest counter after processing each group of 16
requests in both batches. Each group contains 15 allowed calls and
one actual denial. Every observation includes IPC, validation, any
decision storage, measurement overhead and time off CPU. The last
interval extends from decision 64 to the existing end timestamp.
For traced batches it includes append, Signal and drain wait. Extra
counter reads and 6,400 bytes of private sample storage may perturb
timing. Do not use these results as release costs.

After 100 generations plain-slices and traced-slices report generation
and four cumulative ticks from the corresponding batch start. The
[reader](../../../../xtask/src/trace_slices.rs) checks the batch totals
and two ordered rows at each generation, increasing checkpoints and
a nonnegative remainder. The diagnostic JSON contains sums, maxima
and counts of intervals at least 1,562,500 ticks, in order through
decisions 16, 32, 48 and 64, then completion. Index zero is plain.

All six boots shared the same image identifiers. Each row below
covers 300 batches. Counts are intervals, not distinct batches.
The 25 ms classification is descriptive and does not alter the
one-second deadline.

|Capture and mode|1–16|17–32|33–48|49–64|After decision 64|
|---|---:|---:|---:|---:|---:|
|slice1–3 plain|31|34|41|40|0|
|slice1–3 traced|39|33|19|37|7|
|slow1–3 plain|74|93|84|93|0|
|slow1–3 traced|97|88|77|89|13|

Of 499 long traced intervals, 479 occurred through decision 64.
Each group can span many short operations. The observation cannot
identify the responsible call or thread. Collector-only work after
the last decision cannot shorten the already elapsed part of a batch.

## Failure injection

Apply one patch at a time in a disposable tree (gzip -dc and patch -p1)
and use the first command above. Both negative runs exited 2.

* duplicate.patch.gz repeats the traced row at generation 40. The
  launcher expected the next batch total and rejected it. Rebuilding
  test-trace-paired on the clean source passed (recovery).
* stall.patch.gz yields for at least one guest second at index 44 of
  generation 2. The third traced group took 62,616,315 ticks and the
  measured age reached 63,607,594 ticks. Both partial rows preceded
  peer-cutoff and peer-expired. The failure path produces no successful
  batch summary. An unmodified rebuild passed (reset).

Normal replay of ../trace-intervals/series reproduced the archived
timings.json after excluding the replay flag. Both replay runs returned
2 as required for incomplete series. Follow that receipt's replay
commands. For mixed.json.gz replace the first three input logs with
slice1, 3-1 and recovery, preserving their zero return codes.
The ordinary reader rejected the slice capture. The altered scheduling
sample retained its measured costs but failed schedule verification.
The ordinary recovery boot passed the schedule check.

## Equal shares at longer periods

Using the base revision, start a disposable checkout for each schedule.
Keep the original 2 ms per 50 ms profile unchanged. For 3, 4 or 6 ms
apply the corresponding numbered patch. Each changes the three budgets
together and changes both the post-bind duration check and the launcher
receipt. All three contexts retain 4% nominal CPU share each, maximum
extra refills, priorities and IPC authority. Larger budgets allow longer
bursts but increase potential waits after exhaustion. Periods are not
guaranteed dispatch intervals.

    timeout -k 15 540 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

In each of three rounds use budgets 2, 3, 4 and 6 ms in that order.
The first number in the filename is budget, the second round. Values
are median rate loss / p99 increase in percent. Require each below
5 / 10 respectively, plus every protocol and deadline condition.

|Budget and round|Direct|Batch|Combined|Traced batch median ms|
|---|---:|---:|---:|---:|
|2-1|1.61 / 622.46|1.90 / 21.24|0.05 / 20.70|52.27|
|2-2|6.91 / 2.56|1.56 / 1.42|1.43 / 1.44|51.85|
|2-3|-9.80 / 1024.89|-0.18 / 19.28|-0.14 / 19.84|99.06|
|3-1|0.95 / -93.56|1.59 / 1.59|1.67 / -2.17|69.49|
|3-2|8.13 / 1599.44|3.58 / 73.85|3.89 / 54.48|72.37|
|3-3|1.61 / -91.47|-4.27 / -44.65|-2.55 / -1.90|67.31|
|4-1|2.53 / -42.90|1.25 / -42.01|1.25 / -42.01|77.20|
|4-2|2.86 / 94.08|73.79 / -42.70|73.55 / -42.57|79.89|
|4-3|incomplete|deadline|incomplete|–|
|6-1|3.27 / -8.63|-3.28 / -0.83|-1.91 / -0.82|23.07|
|6-2|7.13 / 41.08|7.79 / -3.14|12.45 / -3.15|10.69|
|6-3|2.51 / -97.29|40.85 / -31.59|40.80 / -31.55|122.36|

Four boots met all six limits. Each completed launch confirmed its
bindings. Boot 4-3 stopped at generation 24 before the binding receipt.
The 68,958,034 ticks included 50,130,296 ticks in the plain batch.
No profile met all conditions three times. Keep the ordinary schedule.

## Regression

    cargo fmt --check -p xtask
    cargo test --locked --offline -p xtask
    taskset -c 1,3,5,7,9,11,13,15 make test-host QEMU_TEST_TIMEOUT=300
    taskset -c 1,3,5,7,9,11,13,15 make gate QEMU_TEST_TIMEOUT=300

Formatting, 560 enabled Rust tests (15 ignored), host tests and all
47 QEMU board checks passed. The last check covered two-guest routing
and durable reconciliation. See vnet.tar.gz for selected evidence.
The gate source blob IDs in inputs.gz matched after the run. The
diagnostic pilots preceded additions confined to Rust unit tests.
