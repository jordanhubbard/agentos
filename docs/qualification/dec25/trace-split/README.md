# Separating QEMU's main and vCPU threads

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Previous campaign](../trace-collector/README.md)

## Decision

**Retain the existing launch defaults.** Neither mode met the full
requirements in three attempts. The [six boots](results.jsonl)
shared a loader and image. Five completed all 100 generations.
Only split-1 met all six cost limits. Columns below show median
rate loss / p99 latency change in percent. Each comparison must
remain strictly below 5 / 10. Host wait columns give milliseconds
over the sampled interval only.

|Boot|Main wait|vCPU wait|Direct|Batch|Combined|
|---|---:|---:|---:|---:|---:|
|shared-1|18.59|5.36|−10.65 / 7.05|8.04 / 0.23|12.66 / 0.23|
|split-1|18.45|10.82|4.94 / −39.90|0.25 / 3.26|0.19 / 3.25|
|split-2|23.23|12.19|8.15 / 7355.96|62.96 / 76.71|63.96 / 76.72|
|shared-2|46.51|8.93|11.15 / 1343.84|6.54 / 2.75|5.49 / 3.06|
|shared-3|37.22|16.47|11.28 / 739.09|3.12 / 23.67|3.05 / 23.71|
|split-3|54.63|75.42|incomplete|deadline|incomplete|

[Split-3](split-3.log.gz) reached 63,042,069 guest ticks (1,008.67 ms)
in the **untraced** 64-call batch at generation 8. Its host wait
sample was the highest, but the snapshots provide no correlation
with the guest generation. The [initial replay](initial.log.gz)
expected six zero statuses and failed on the actual exit 2. The
[reader](../../../../xtask/src/qualification/trace_series.rs) now
reports batch overruns only for matching guest and launcher failure
records with an unambiguous overrun row and an elapsed interval at
or above one second. It still fails the affected boot. Zero elapsed
ticks, conflicting verdicts and out-of-range fields cannot establish
a deadline miss. Failed launches supply no cost estimate.

The earlier [placement experiment](../../dec24/trace-placement/README.md)
assigned a mask to the whole process. Here both modes launch QEMU on
logical CPUs 4 and 6, which belong to [different physical cores](cores.txt)
on the same i9-14900KF. The shared mode retains the mask. Split mode
pins main to CPU 6 and the single Arm TCG vCPU to CPU 4. It changes
only test processes. Other host tasks can still run on both cores.
No exclusive host CPU reservation or different guest budget is implied.

The [Linux plugin](affinity.c) checks the original mask, sets and
reads back each requested affinity and records its role, PID, TID,
membership of CPUs 4 and 6 and running CPU. It installs no guest
instruction callbacks. It runs with emulator privileges. The
[private launcher](launcher.patch) marks both modes. The ordinary
reader refuses these captures. This distinction depends on a trusted
launcher and intact output.

The [replay](../../../../xtask/src/qualification/trace_placement.rs)
binds the startup records to each launch PID and to three separate
Linux snapshots. Each .sched row gives observation number, PID, TID,
allowed list and the three values from the task's schedstat file.
The output gives changes in run queue wait nanoseconds for main and
vCPU from snapshot one through three. These short samples establish
observed placement and scheduler activity only. They cannot attribute
delays to individual guest requests.

## Reproduce

Use a disposable copy of 07235ee9 with the [paired setup](../../dec24/trace-paired/README.md#procedures)
and Microkit 2.3.1-agentos-e60776ac-cr2 (sdk-v080). Use QEMU 10.2.1
on Linux with the [pinned plugin header](../../dec24/trace-scheduler/README.md)
in a private directory named by SCHED_WORK. The build checks both
header and kernel. Set PROOF to this directory on the reader revision.
Do not use the hardcoded masks on a host with a different topology.

```sh
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/affinity.c"
git apply "$PROOF/launcher.patch"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
for id in shared-1 split-1 split-2 shared-2 shared-3 split-3
do
    export AOS_AFFINITY_MODE="${id%-*}" AOS_AFFINITY_OUT="$SCHED_WORK/$id.csv"
    timeout -k 15 540 taskset -c 4,6 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$SCHED_WORK/$id.log" 2>&1
    echo "$?" >"$SCHED_WORK/$id.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img
done
```

In a separate shell, after each startup CSV has both rows, record
the two threads while QEMU is running. Set id to the current label.

```sh
pid=$(head -1 "$SCHED_WORK/$id.csv" | cut -d, -f2)
vid=$(tail -1 "$SCHED_WORK/$id.csv" | cut -d, -f3)
for k in 1 2 3
do
    sleep 1
    for tid in "$pid" "$vid"
    do
        f="/proc/$pid/task/$tid"
        mask=$(awk '/Cpus_allowed_list:/{print $2}' "$f/status")
        echo "$k $pid $tid $mask $(cat "$f/schedstat")"
    done
done >"$SCHED_WORK/$id.sched"
```

[Wrong mask](wrong-mask.txt), [unknown mode](wrong-mode.txt) and
[existing output](duplicate.txt) each exited 1 at plugin installation.
The first two created no receipt and the last preserved its sentinel.
Use split on CPU 6 alone, unknown on 4,6 or split on 4,6 with
AOS_AFFINITY_OUT already populated. For each case set mask to the
corresponding CPU list and run

```sh
timeout -k 2 6 taskset -c "$mask" qemu-system-aarch64 -machine virt -cpu cortex-a57 -smp 1 -nodefaults -display none -S -plugin "$AOS_SCHED_PROBE"
```

## Reader regression

On the reader revision, replay the archived captures with

```sh
cargo test --locked --offline -p xtask --lib trace_placement -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
```

The [negative replay](rejected.json) placed split-1 through split-3
in slots 1 through 3 of an empty AOS_TRACE_REPLAY directory, with
decompressed logs and the original Make statuses. The other 27 slots
were empty. The first two reported excluded diagnostics. The third
reported the untraced timeout. No placement probe counts as an
ordinary qualification sample. The [ordinary replay](ordinary.log)
of the [previous campaign](../trace-collector/README.md#reproduction)
returned 2 for the same cost failure. Timings, threshold crossings,
IPC, long pairs, image, authority and summary reports each compared
byte for byte with the previous offline results.

The [host suite](host.log.gz) passed. The [xtask tests](xtask.log.gz)
reported 534 passed and ten ignored. [Three focused tests](replay.log) passed.
