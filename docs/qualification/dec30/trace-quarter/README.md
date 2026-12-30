# Retained child scheduling under paired trace pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Burst criteria](criteria.txt) · [Stop criteria](stop-criteria.txt) ·
[Launches](order) · [Captures](paired/) · [Sources and SDK](versions)

## Decision

Keep production unchanged. [The screen](screen.gz) exited 2.
All 16 QEMU boots passed protocol. Neither candidate met all costs
in any of its three ordinary trials. Every 250 µs Yield trial in the
first comparison charged more CPU than its 1000 µs control. The
completion trap comparison recorded less CPU and shorter lifetimes
in each pair. Even there, direct rate loss in stop1 and stop3 exceeded
5%, and stop2 direct p99 grew by over 5700%. The two clean stock
restorations had identical image hashes but only the first passed all
six costs. These small samples do not isolate the cause of the variation.

The following pairs are median throughput loss / p99 latency growth
in percent. Negative favors tracing. Each comparison uses unrounded
guest ranks, strict limits of 5 / 10 and the same boot's plain arm.
Elapsed covers generation one through final teardown of generation
100. Charge is cumulative child CPU. Fresh-context stock boots omit
retained accounting.

| Boot | Elapsed s | Charged µs | Direct | Batch | Combined |
|---|---:|---:|---:|---:|---:|
|control1|13.37|17849|3.76 / 2758.51|15.15 / 1.46|16.86 / -31.21|
|trial1|11.1|21400|7.3 / 116.18|-573.86 / 1.78|-571.59 / 1.63|
|trial2|14.06|27759|-2.68 / 2738.66|44.9 / 108.78|44.93 / 109|
|control2|15.11|18151|1.74 / -2.58|8.68 / 0.94|9.1 / 4.55|
|control3|13.56|18526|5.63 / 22392.27|-18.12 / 102.85|-7.03 / 103.22|
|trial3|14.4|26972|6.29 / 242.3|-15.22 / 2.23|-9.58 / 3.69|
|stall|14.73|36195|4.07 / 118.34|-646.45 / 4.71|-641.6 / 5.54|
|stock|—|—|4.17 / -97.85|0.7 / 0.16|-0.24 / -36.26|
|stop1|9.9|13407|9.38 / 74.46|35.87 / 1.27|33.9 / 1.44|
|yield1|10.05|20683|6.6 / -99.42|22.95 / 0.41|22.08 / -0.79|
|yield2|12.45|25486|7.19 / -92.19|-8.79 / -3.25|-8.75 / -3.68|
|stop2|12.17|14926|4.34 / 5767.71|-17.51 / 23.39|-17.59 / 23.46|
|stop3|11.16|14410|6.17 / -78.99|-17.33 / -0.16|-17.25 / -0.45|
|yield3|11.86|22839|8.22 / 9.58|11.96 / 52.53|13.18 / 52.54|
|silent|13.01|28785|9.92 / 482.05|50.94 / 85.16|53.75 / 85.3|
|restored|—|—|0.37 / 24.58|38.26 / 0.28|35.07 / 0.03|

The two silent generation 50 waits reached 127864910 and 125084529
ticks respectively. All later children completed. All 1400 retained
prefixes met the charge limit. [Replay](replay.gz) passed the new
reader, previous burst comparison and bounded replay, including the
older cost miss and rejection of altered authority. The reader also
refused a [duplicate](duplicate.gz) made by replacing stop2.log.gz
with stop1.log.gz in a private copy and running the replay with
SCHED_WORK pointing to that copy. [Host checks](host.gz) passed
with 662 focused tests and 145 ignored. The unit test rejects a
one-microsecond excess at the first prefix and swapped receipts.


## Design

The [earlier screen](../../dec29/trace-retained-burst/) saw one
passing cost result among three Yield boots. Keep the serial requester,
UART service, collector, IPC, release order, original plain arm and
one-second deadline. Measure two questions independently on Arm virt,
one Cortex-A57 TCG vCPU with the release seL4 MCS kernel.

1. With cooperative Yield after completion, does a smaller initial
   allowance help? Compare [1000 µs per 100 ms](control.patch.gz)
   and [250 µs per 25 ms](trial.patch.gz). Each retains one scheduling
   context across 100 children. Check cumulative charge at every prefix
   against the initial grant plus floor(elapsed ticks / 6250), keeping
   one percent at 62.5 MHz.
2. At 250 µs per 25 ms, can a [completion trap](stop.patch.gz)
   reduce post-signal activity? Compare against three additional
   Yield controls at that same reservation. Each test retains pressure
   through both arms, with completion polling and revocation afterwards.
   Any reduction in runnable load limits comparison to the original
   workload. Both screens remain outside production qualification.

[Parent setup](../../../../tests/child-spawn/parent_pd.c) installs
the root fault handler only for generation zero. The [linked stop child](stop.asm.gz)
signals at 0x40010c, branches for generation zero to the withheld
page test and otherwise reaches UDF at 0x400114 if scheduled.
In the pinned [MCS fault path](https://github.com/jordanhubbard/agentos-vendor-sel4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/kernel/faulthandler.c)
a null handler leads to ThreadState_Inactive. CONFIG_PRINTING is
disabled. [Suspend](https://github.com/jordanhubbard/agentos-vendor-sel4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/kernel/thread.c)
still removes the TCB from scheduling before unbind and revoke.
The parent can suspend first. These observations cannot establish
a count of executed traps, authenticate completions or force a hostile
child to cooperate. The fault is an experiment with no production
deployment or additional authority.

## Reproduction

For fresh measurements use a disposable checkout at [base](base) with
the submodules and SDK in versions. The path here was
`/var/tmp/cm5-page-d38f7d6af/quarter`. Absolute build paths occur in
loader debug data. Replay binds the actual loader and image digests
for these launches separately from the earlier campaign. Set D to
the absolute archive directory outside the checkout, export MICROKIT_SDK
and SEL4_SDK to the same SDK, TMPDIR=/var/tmp and CARGO_NET_OFFLINE=true.
Use the sequence in order. For each non-stock run use

    gzip -dc "$D/$variant.patch.gz" | git apply -
    timeout -k 10 540 taskset -c 8,10,12,14 make -j4 test-child-budget-reuse QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    gzip -dc "$D/$variant.patch.gz" | git apply -R -

Choose control for control1–3, trial for trial1–3 and yield1–3,
stop for stop1–3. For stall use trial and for silent use stop,
substituting test-child-budget-timeout in both. For stock and restored
run test-trace-paired without patches. Host load can affect timing.
The independent OS gate ran on CPUs 24–31 during part of the experiment.

Use the committed reader with the archive for validation

    make GUEST_OS=none qualification-trace-quarter-replay qualification-trace-retained-burst-replay qualification-trace-bounded-replay
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none qualification-trace-quarter-screen

Replay checks the observations including negative results. The screen
additionally requires a policy to meet all cost and lifetime criteria
on all three comparisons. Neither can qualify the fresh-context
[30-boot gate](../../dec29/trace-bounded/).
