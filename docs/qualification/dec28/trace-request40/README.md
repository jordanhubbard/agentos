# Shorter requester period under serial pressure (#492)

[Prior scheduling traces](../../dec24/trace-preempt/) frequently found
the requester waiting during long batches. Would more frequent budget
replenishment at the same CPU share help? The [experiment](request.patch.gz)
changes only the requester from 2 ms every 50 ms to 1.6 ms every 40 ms
and checks the new binding in the root task and launcher. Serial and
collector stay at 2/50 ms. The smaller budget may also run out earlier.

See [criteria](criteria.txt), [toolchain and revision](versions.txt),
[launch order](order.txt) and [captures, return codes and image hashes](paired/).
Each ordinary boot pairs 100 plain and traced generations with one direct
call and a 64-call batch per arm. The combined measurement sums the two
durations within each generation. Each cell shows median rate loss and
p99 latency increase in percent. Both must be strictly below 5 and 10
respectively. Negative values favor tracing.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|stock-1|−14.93 / 3.67|48.59 / −13.62|57.79 / −13.69|
|req40-1|49.02 / −48.15|10.19 / −15.88|9.61 / −12.87|
|req40-2|40.17 / −33.70|35.55 / −16.31|36.55 / −20.03|
|stock-2|0.12 / −2.10|2.96 / 25.46|2.49 / 25.60|
|stock-3|11.06 / 3.61|3.63 / 25.62|3.71 / 48.52|
|req40-3|4.44 / −18.73|15.60 / 6.33|12.45 / 6.45|

All six boots completed within the per-generation one-second bound.
None passed all cost checks. The shorter period met the p99 limit
in all three boots but missed batch and combined throughput each time.
Keep the stock schedule and leave #492 open. The candidate failed the
screen for a fresh 30-boot campaign.

## Timing and failure checks

[Replay](replay.gz) emits [measurements](measurements.jsonl). WINDOWS
uses disjoint ranges starting at 0, 35, 45 and 55 ms for direct, IPC
and batch elapsed times. It also bins the absolute batch difference
by sign for each generation. At least 55 ms elapsed in 186/300 traced
stock batches and 230/300 traced candidate batches. The 62.5 MHz guest
counter includes descheduling. These windows cannot identify refill
events or separate host contention from guest execution on this shared
QEMU Arm virt TCG host.

One separate [v3 diagnostic](../trace-call-spans/) per schedule counted
147 stock and 144 candidate traced STATUS calls lasting at least 25 ms
out of 6,400 each. The pre-append remainder outside those calls reached
25 ms in 3 stock and 16 candidate traced batches. These instrumented
runs are excluded from the cost table.

The candidate also passed serial RX pressure with 40 bursts of 1,024
bytes, overflow and recovery. All nine launches returned zero. In a
copy of req40-1, swapping the requester and serial budget/period pairs
caused the expected [schedule rejection](reject.gz). The replay suite
also checks a one-microsecond mismatch and a collector swap.

## Reproduction

From the repository root, replay the archived runs with
`make GUEST_OS=none qualification-trace-request40-replay`. A successful
replay checks provenance and behavior and reports cost failures.

For fresh captures use a disposable clean worktree at the revision in
[versions.txt](versions.txt), the indicated release SDK in MICROKIT_SDK
and the repository's QEMU build prerequisites. Use the replay target
from this PR against the resulting directory. The replay pins the image
identities, so a different build needs independent review.

```sh
set -e
work=$(mktemp -d)
mkdir "$work/paired"
# Set D to the absolute path of this evidence directory.
gzip -dc "$D/request.patch.gz" > "$work/request.patch"
for tag in stock-1 req40-1 req40-2 stock-2 stock-3 req40-3 rx slice-req40 slice-stock
do
    case "$tag" in
        req40-1|req40-3) git apply "$work/request.patch" ;;
        stock-2|slice-stock) git apply -R "$work/request.patch" ;;
    esac
    case "$tag" in
        rx) target=test-serial-rx-pressure ;;
        slice-*) target=test-trace-slices ;;
        *) target=test-trace-paired ;;
    esac
    file="$work/paired/$tag"
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 > "$file.log" 2>&1 || rc=$?
    echo "$rc" > "$file.rc"
    gzip -nc "$file.log" > "$file.log.gz"
    sha256sum _build/qemu_virt_aarch64/agentos.img > "$file.sha256"
    test "$rc" = 0
done
echo "$work"
```

From the replay checkout with the same absolute `work` path, run
`make GUEST_OS=none qualification-trace-request40-replay SCHED_WORK="$work"`.

## Regression checks

[Host checks](host.gz) passed. The xtask run had 693 passes and 90
ignored tests. The five replay targets passed their evidence checks,
including reproduction of the historical shared STATUS cost failure.
No general OS gate was run for this analysis and replay change.

```sh
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 16-25 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 16-25 cargo test --locked --offline -p xtask
make -j1 GUEST_OS=none qualification-trace-request40-replay qualification-trace-call-spans-replay qualification-trace-wake-bounds-replay qualification-trace-call-series-replay qualification-trace-twin-replay
```
