# Child CPU use after notification under serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base sources](base.gz) · [Replay](replay.log)

The parent starts a child and exhausts its object pool before timing
serial requests. It waits for the child only after both batches. The
child signals and loops on WFE. At priority 50 this child can run while
higher-priority threads are blocked or waiting for budget. Does explicitly
yielding after success prevent the observed latency spikes?

## Pilots without a host observer

[Change only the successful nonzero-generation park](park.patch) and
mark the image after timing. [Linked code](yield.asm.txt) at 0x400118
repeats the Yield syscall. Generation zero still probes withheld memory.
All three boots of one image passed protocol, authority, loss, recovery
and deadline checks. Only boot 2 met all cost limits. Each cell shows
median rate loss and p99 latency increase in percent from [guest ticks](data.jsonl).

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](park-1.log.gz)|8.23 / 5156.86|−0.34 / −15.73|0.54 / −15.69|
|[2](park-2.log.gz)|1.60 / −49.27|2.77 / −33.51|2.68 / −33.61|
|[3](park-3.log.gz)|7.76 / −94.65|1.09 / 1.26|1.33 / 1.17|

## When the child runs

In two separate boots a [host plugin](probe.c) counts visits to the
child park loop. HINT 100 precedes Signal and 101 precedes WFE or Yield.
HINTs 96–99 bracket the original clock readings. The CSV fields are scope,
cumulative pre-Signal markers, park visits since the previous window
ended and park visits within this window. The first gap starts at boot.
Activity after the final window is outside these counts. Each generation
has two direct windows then two batches, traced first on odd generations.
The [replay](../../../../xtask/src/qualification/trace_calls.rs) joins
each window to the corresponding guest duration. Long means at least
25 ms, a diagnostic threshold only.

|Log and counts|Scope|Neither|Long only|Park only|Both|
|---|---|---:|---:|---:|---:|
|[WFE](wfe.log.gz) [CSV](wfe.csv)|Direct|174|0|17|9|
|WFE|Batch|32|66|23|79|
|[Yield](yield.log.gz) [CSV](yield.csv)|Direct|184|2|8|6|
|Yield|Batch|42|84|15|59|

WFE produced 9,759,020 callbacks and Yield produced 100. The observer
changes runtime and the callback costs differ dramatically. These counts
are neither cycles nor CPU utilization. Child execution may follow
requester blocking. Two long direct waits had no park entry within the
window even with Yield. This does not exclude activity just before the
window or other child work. Keep the original workload and #492 open.
No pilot contributes to the release series.

## Reproduction

Use a disposable tree at bbfe28e7 with release SDK 0.8.0, Arm virt,
Cortex-A57, one TCG CPU, QEMU 10.2.1 on Linux, and PROOF set to the
absolute path of this directory from the evidence revision. Use the
[header and SDK setup](../trace-scheduler/README.md) and a fresh private
SCHED_WORK. The plugin runs with emulator privileges. Use isolated test
images only. The Make target verifies the pinned header and kernel.

```sh
set -eu
git apply "$PROOF/park.patch"
for i in 1 2 3
do
    timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"park-$i.log" 2>&1
    sha256sum _build/qemu_virt_aarch64/agentos.img
done
llvm-objdump -d _build/qemu_virt_aarch64/child_spawn_child.elf
git apply -R "$PROOF/park.patch"
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/probe.c"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
git apply "$PROOF/observe.patch"
for mode in wfe yield
do
    if test "$mode" = yield; then git apply "$PROOF/yield.patch"; fi
    export AOS_SCHED_OUT="$SCHED_WORK/$mode.csv"
    timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$mode.log" 2>&1
    sha256sum _build/qemu_virt_aarch64/agentos.img
done
```

Run `cargo test --locked --offline -p xtask --lib successful_child_idle -- --nocapture`
on the evidence revision to replay all five receipts. New timings will vary.

[make test-host](host.log.gz) passed. [The xtask suite](xtask.log.gz) passed 519 tests with ten ignored on the [host sources](host.gz).
