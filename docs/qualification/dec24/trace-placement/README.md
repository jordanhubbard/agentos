# Host placement and paired serial latency

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance](../../acceptance.md#paired-arm-service-under-host-placement-changes-492) ·
[Host topology](topology.txt) · [Timing rows](data.jsonl)

## Decision

No placement met all limits on three boots. Leave the existing launch
defaults in place. The 12 trials used the [same guest image](../trace-deadline/live.image)
as the ordinary interleaved workload. Of ten complete boots, h3 and u3
met all cost thresholds. Both remaining boots failed the one-second
drain deadline. Do not combine profiles for qualification.

On madmax, Linux 7.0.0-48-generic with an i9-14900KF, CPU 8 has
a sibling on CPU 9 and a reported maximum of 6 GHz. CPU 28 has no
sibling and a reported maximum of 4.4 GHz. These are topology
properties. The actual operating frequencies were not measured.
Both use intel_pstate and the powersave governor. CPU placement
applied only to each Make process and its descendants. Other users
and jobs can still run on those CPUs. A separate gate ran concurrently.

* e used CPU 28 and p used CPU 8.
* h used CPU 8 with a per-task minimum utilization hint of 1024.
* u applied that same hint on CPU 28 after the initial rotation.

Linux describes [utilization clamping](https://docs.kernel.org/scheduler/sched-util-clamp.html)
as a hint. A sampled effective minimum cannot establish a particular
processor speed. No system settings were changed. A snapshot roughly
two seconds after QEMU startup identified the main PID and three
threads including the main thread. Each had the intended allowed CPU
and effective minimum, maximum 1024, policy 0 and priority 120.
These observations cover a single instant per boot.

## Results

Each row links the board log and the thread snapshot. The direct,
batch and combined columns give median rate loss and p99 increase
in percent. Negative values favor the traced mode. Plain medians
use 62.5 MHz guest ticks. Drain is maximum elapsed ms rounded to
nearest for complete boots. Failures report the expired interval.

|Run|Plain direct median|Direct|Batch|Combined|Drain ms|
|---|---:|---:|---:|---:|---:|
|[e1](e1.log.gz) · [CPU](e1.thread)|6658|−1.35 / 5.52|1.75 / 40.10|2.42 / 40.26|300|
|[p1](p1.log.gz) · [CPU](p1.thread)|3350|6.00 / 226.38|−1.63 / 50.97|−3.72 / 95.08|300|
|[h1](h1.log.gz) · [CPU](h1.thread)|3562.5|1.81 / 978.94|−65.54 / 0.60|−6.07 / 17.63|147|
|[p2](p2.log.gz) · [CPU](p2.thread)|3575.5|4.62 / 890.98|10.95 / −1.30|11.83 / −1.34|298|
|[h2](h2.log.gz) · [CPU](h2.thread)|3646|−2.50 / −75.49|−8.78 / 15.46|−9.17 / 11.27|100|
|[e2](e2.log.gz) · [CPU](e2.thread)|6801.5|−1.08 / 1.09|2.65 / 19.35|2.75 / 19.40|856|
|[h3](h3.log.gz) · [CPU](h3.thread)|4427|−5.95 / −4.10|−3.41 / −10.73|−4.16 / −11.16|449|
|[e3](e3.log.gz) · [CPU](e3.thread)|6803.5|2.00 / 0.40|1.08 / 98.03|1.54 / 97.48|651|
|[p3](p3.log.gz) · [CPU](p3.thread)|3302.5|2.19 / 281.06|−16.28 / −45.85|−10.11 / −44.79|98|
|[u1](u1.log.gz) · [CPU](u1.thread)|—|Generation 24 expired|—|—|1550|
|[u2](u2.log.gz) · [CPU](u2.thread)|—|Generation 4 expired|—|—|1401|
|[u3](u3.log.gz) · [CPU](u3.thread)|6631.5|2.36 / 3.37|1.58 / −19.80|4.37 / −19.78|754|

Both expired windows contained an intervening plain batch longer
than 650 ms. Their traced batches including drain took 897.47 and
704.02 ms. The e trials met the direct limits but missed batch p99
on every boot. The p trials had lower plain direct medians and
missed direct p99 throughout. A relative cost bound depends on
both sides of the comparison.

## Reproduction

Use the [lab setup](../../runbook.md) with SDK 0.8.0 and QEMU
10.2.1 Arm virt TCG on the recorded host. The [replay test](../../../../xtask/src/qualification/trace_placement.rs)
checks image equality, thread settings, functional results, authority,
pressure and timing rows. It rejects a wrong CPU, utilization hint,
main PID or duplicated sample. It checks both expired generations
and their total ticks. The [selected build inputs](rotated.gz)
precede that test-only addition.

```sh
set -eu
cargo test --locked --offline -p xtask --lib paired_placement_receipts
unset AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_BATCH AOS_SCHED_OUT AOS_SCHED_PROBE AOS_TRACE_PAIRED
out=$(mktemp -d)
for k in e1 p1 h1 p2 h2 e2 h3 e3 p3 u1 u2 u3
do
    case "$k" in
        e*) set -- taskset -c 28 ;;
        p*) set -- taskset -c 8 ;;
        h*) set -- taskset -c 8 uclampset -m 1024 -M 1024 ;;
        u*) set -- taskset -c 28 uclampset -m 1024 -M 1024 ;;
    esac
    log="$out/$k.log"
    timeout -k 20 540 "$@" make test-trace-paired QEMU_TEST_TIMEOUT=300 >"$log" 2>&1 &
    job=$!
    while kill -0 "$job" 2>/dev/null && ! grep -q '^\[xtask:test\] QEMU pid=' "$log"
    do
        sleep 0.5
    done
    pid=$(sed -n 's/^\[xtask:test\] QEMU pid=//p' "$log")
    sleep 2
    if test -n "$pid" && test "$(readlink /proc/"$pid"/exe)" = "$(readlink -f "$(command -v qemu-system-aarch64)")"
    then
        {
            date -u
            for w in /proc/"$pid"/task/*
            do
                basename "$w"
                grep -E '^(Name:|Cpus_allowed_list:)' "$w/status"
                grep -E '^(effective uclamp|policy|prio)' "$w/sched"
            done
        } >"$out/$k.thread"
    fi
    rc=0
    wait "$job" || rc=$?
    echo "$rc" >"$out/$k.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$out/$k.sha256"
done
```

The final [host checks](host.log.gz) and [Rust suite](xtask.log.gz)
passed. Rust reported 483 passes and 10 ignored tests. The [final
source list](checks.gz) differs from the [gate list](../trace-contiguous/gate.gz)
by the placement replay test and its test-only module declaration.
