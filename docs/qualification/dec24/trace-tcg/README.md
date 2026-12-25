# Paired trace cost on two SMT cores

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Pre-launch criteria](criteria.txt) · [Replay](../../../../xtask/src/qualification/trace_calls.rs)

The [earlier execution-mode trial](../trace-roundtrip/README.md#pilots-without-counter-or-instruction-probes)
on logical CPUs 20–23 passed every limit on two of three single-thread
boots and none of three multi-thread boots. Repeat the ordering on
CPUs 4–7 of the i9-14900KF, two physical cores with both siblings.
See [topology](../callback511/cpus.txt). These are independent pilots
at different revisions and host loads. No exclusive CPU assignment,
causal claim about host placement or real hardware timing follows.

The [launcher](launcher.patch) changes only host QEMU threading.
The guest has one Cortex-A57 CPU and the ordinary 62.5 MHz counter.
The six boots share the same loader and board image. Each completed
100 alternating paired generations, 64 calls per batch, ordered slot
denials, collector stall and recovery, fixed pool pressure, authority
checks and the one-second limit. [Procfs samples](observation.txt)
cover five boots beginning with multi-1. Each has the ID and QEMU PID,
selected arguments, affinity, then per-thread Linux schedstat counters
at one instant. Single-1 has only the launcher record. The counters
cannot attribute a delay to one request.

## Measurements

Signed percentages show median rate loss and p99 latency increase.
Each pair must be below 5% and 10% respectively. Negative values
indicate improvement. [Timing rows](data.jsonl) preserve full precision.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|single-1|10.25 / 7.27|0.15 / 50.11|0.21 / 50.27|
|multi-1|16.04 / 203.30|0.35 / 3.12|0.42 / 3.50|
|multi-2|1.25 / 2996.45|−0.35 / −4.22|−0.15 / −4.09|
|single-2|−1.83 / −98.09|0.78 / −4.94|0.55 / −5.27|
|single-3|12.66 / 4398.37|2.89 / 49.20|3.39 / 49.23|
|multi-3|6.31 / 6.66|1.87 / 8.69|2.07 / 0.81|

Only single-2 met all limits. All three direct p99 misses had
[lower bounds on IPC alone](limits.json) already above the limit
against the complete plain request. Holding IPC times fixed, removing
all post-return work could not clear those three misses. Altering
the producer can itself change later scheduling. The timing data
do not separate host waits from kernel or service execution.
Neither variant advances to a 30-boot run. Keep the standard launcher.

## Reproduce

Use the [paired lab](../trace-paired/README.md#procedures) at 750b08c598
with [these source IDs](base.gz) and the [lockfile](../trace-capacity/qualification.lock).
In a disposable local checkout with PROOF pointing at this directory,
clear trace overrides and run

```bash
git apply "$PROOF/launcher.patch"
for id in single-1 multi-1 multi-2 single-2 single-3 multi-3; do
    rc=0
    AOS_TRACE_TCG=${id%-*} timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
    echo "$rc" >"$id.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
done
git apply -R "$PROOF/launcher.patch"
```

On the evidence revision run `cargo test --locked --offline -p xtask paired_tcg_execution_modes`.
The reader rejects the lab marker for ordinary qualification. Diagnostic
replay verifies launch identity, timing summaries, phase bounds and
distinct samples against the archived boots.

[make test-host](host.log.gz) passed. The [xtask suite](xtask.log.gz)
passed 513 tests with 10 ignored on the [host test sources](host.gz).
