# Timer slack at Arm emulator startup

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight criteria](criteria.txt) · [Source IDs](base.gz)

**The attempted comparison did not produce two effective settings.**
The launcher's readback alternated between 50,000 ns and 1 ns.
The [plugin](slack.c) observed 1 ns in the QEMU main thread at
installation and again in the vCPU initialization callback. The CSV
fields are stage, PID, TID, Linux timer slack in ns and thread name.
These callbacks do not read the guest. They say nothing about later
changes to the same thread, other workers, actual wakeup latency or
CPU frequency.

To distinguish a launcher failure from a QEMU change, I separately
traced startup of the same binary without a plugin or guest payload.
Both [50,000 ns](50000.trace) and [1 ns](1.trace) launches called
PR_SET_TIMERSLACK with argument 1 successfully. The three second
timeout stopped each paused emulator. Neither is a boot test.

The first [setup](setup.patch) used a procfs path absent on this host.
[Make failed](setup.log.gz) before a QEMU PID was recorded. The
[corrected disposable launcher](launcher.patch) uses /proc/self and
the observer reads its own setting with prctl. No host service or
global setting changed. Keep launcher defaults and reject these marked
logs in the ordinary cost gate.

## Reproduction

Use the [paired lab](../trace-paired/README.md#procedures) at 2b2701e9
with Linux, SDK 0.8.0 release, QEMU 10.2.1 Arm virt TCG, one Cortex-A57,
a private checkout and [pinned plugin header](../trace-scheduler/README.md).
Set PROOF to this evidence directory on the later revision and export
SCHED_WORK pointing to a fresh private directory containing qemu-plugin.h.
Plugins execute with the emulator's host authority. Use disposable images.

```sh
set -eu
for ns in 50000 1
do
    (printf '%s\n' "$ns" >/proc/self/timerslack_ns || exit 1
     exec timeout -k 2 3 strace -f -o "$ns.trace" -e trace=prctl qemu-system-aarch64 -machine virt -cpu cortex-a57 -nodefaults -display none -S) >"$ns.out" 2>&1 || test "$?" = 124
done
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/slack.c"
git apply "$PROOF/launcher.patch"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
for id in default-1 tight-1 tight-2 default-2 default-3 tight-3
do
    case "$id" in default*) ns=50000 ;; *) ns=1 ;; esac
    export AOS_SLACK_OUT="$SCHED_WORK/$id.csv"
    rc=0
    (printf '%s\n' "$ns" >/proc/self/timerslack_ns || exit 1
     exec timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300) >"$id.log" 2>&1 || rc=$?
    echo "$rc" >"$id.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
done
```

## Repeatability under the same startup setting

All six launches used one image and passed functional checks. Three met
every cost limit. Each cell gives median rate loss / p99 increase in
percent from [the timing records](data.jsonl). Names describe the
launch request. No comparison by effective slack is possible.

|Log and readback|Direct|Batch|Combined|
|---|---:|---:|---:|
|[default-1](default-1.log.gz) [CSV](default-1.csv)|7.54 / -7.06|0.25 / 22.75|-0.24 / 2.72|
|[tight-1](tight-1.log.gz) [CSV](tight-1.csv)|3.54 / -14.56|-0.26 / -31.84|-1.57 / -31.10|
|[tight-2](tight-2.log.gz) [CSV](tight-2.csv)|6.26 / 14810.01|-440.43 / 2.83|-1.85 / 2.73|
|[default-2](default-2.log.gz) [CSV](default-2.csv)|0.36 / -5.20|2.35 / -34.07|2.85 / -0.79|
|[default-3](default-3.log.gz) [CSV](default-3.csv)|5.05 / 3777.50|-0.10 / 65.44|0.28 / 65.35|
|[tight-3](tight-3.log.gz) [CSV](tight-3.csv)|0.61 / -34.08|-1.40 / -29.92|-0.65 / -29.91|

Run `cargo test --locked --offline -p xtask --lib paired_timer_slack`
on the evidence revision. The [replay](replay.log) checks image identity,
launch PID, distinct thread IDs, effective settings, operational checks
and recomputed ticks. It rejects altered readings, mismatched PID,
duplicated probe output and wrong launcher settings. The ordinary reader
refuses the diagnostic marker. This is an accidental mixing check only.
The [first replay](misstaged.log) had files from the preceding child
experiment in its temporary directory. Restaging these six captures
resolved the missing file without rerunning any guest.

[make test-host](host.log.gz) passed. [The xtask suite](xtask.log.gz) passed 521 tests with ten ignored on the [host sources](host.gz).
