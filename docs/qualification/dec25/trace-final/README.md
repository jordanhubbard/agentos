# Final trace capture and caller-funded STATUS

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492).
Base a5b522a1, [same build setup](../trace-pump/README.md), shared
i9-14900KF Linux host, QEMU 10.2.1 Arm virt, one Cortex-A57 TCG vCPU,
Microkit 2.3.1-agentos-e60776ac-cr2 release. Use separate disposable
build trees for the diagnostic and pressure runs. No physical tests.

## A failure between verdict and shutdown

[Acceptance](late.txt). The parallel harness checked the live log
and joined the serial thread, but recorded the live result without
checking the final capture. For a deterministic negative test append
a synthetic failure to wave 1 slot 3 after teardown. This exercises
the host decision on a real boot with a deliberately altered file.
It does not indicate a guest fault. Both archives include the
altered log. Apply [before.patch.gz](before.patch.gz) to the base
and [after.patch.gz](after.patch.gz) to this revision respectively.

    gzip -dc "$evidence/$variant.patch.gz" | patch -p1
    timeout -k 15 1250 taskset -c 16-31 make -j4 test-peer-pressure QEMU_TEST_TIMEOUT=300

|Reader|Rows|Slot 3 in first wave|Command exit|
|---|---:|---|---:|
|[Before](before.tar.gz)|24|Incorrectly accepted|[0](before.log.gz)|
|[After](after.tar.gz)|8|Late child failure|[2](after.log.gz)|

The [reader](../../../../xtask/src/cmd_test.rs) keeps the validated
live serial string until teardown. The last required marker is the
ledger result before park. Only a line ending may still arrive.
Reject a missing prefix, extra payload or explicit failure anywhere.
This also covers the single and CPU comparison paths. Each parallel
board holds up to one additional MiB until comparison. This check
cannot authenticate a malicious producer or protect files after the
check. The loader and guest hashes matched across the injection runs.
The other seven boards in the fixed run passed and wave 2 never started.

## Scheduling and transport pilots

[Criteria](criteria.txt). On a5b522a1 use [fast.patch.gz](fast.patch.gz)
or the [original donor patch](../trace-donor/donor.patch) for full,
one at a time. Both bind the serial scheduling context to the existing
IRQ notification and use caller funding for synchronous work. The
three reservations remain 2 ms per 50 ms. This changes accounting.
Fast also uses the [compact experiment](../trace-shape/README.md)
with one slot register and four reply registers, malformed probes
and a comparison with the ordinary frame. Full retains the original
eight words. No change to normal authority, protocol or reservations
was adopted. Run fast then full, with the pressure experiment on
separate host CPUs in a second tree.

    for t in test-trace-paired test-trace-paired test-trace-paired test-serial-rx-pressure; do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done

[Raw costs](data.jsonl). All six completed 100 generations.
[Fast RX](fast-rx.log.gz) and [full RX](full-rx.log.gz) also passed.
Median rate loss / p99 increase in percent. Negative means faster.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[fast-1](fast-1.log.gz)|-18.75 / 43.89|67.85 / 4.13|65.96 / 4.13|
|[fast-2](fast-2.log.gz)|1.88 / 7.43|49.73 / 1.02|73.03 / 0.76|
|[fast-3](fast-3.log.gz)|3.72 / 345.92|45.86 / 1.16|48.43 / 1.44|
|[full-1](full-1.log.gz)|2.3 / 3233.25|0.62 / 7.23|0.67 / 7.24|
|[full-2](full-2.log.gz)|2.56 / -0.11|0.88 / 0.32|0.86 / 0.32|
|[full-3](full-3.log.gz)|4.26 / -96.88|1.11 / 0.12|1.11 / 0.16|

Full met all costs twice. In its first boot traced direct p99
(generation 17) took 2,400,192 ticks through IPC and 284 more through
publication. Even removing those 284 ticks would leave a miss against
72,016 plain ticks. Both sides had maxima above 2.4 million ticks.
Fast missed batch throughput on every boot. Keep both diagnostics
outside the ordinary cost series.

## Unmodified workload on the revised reader

Remove all lab patches. Run the pressure command above in the host
tree after these checks.

    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300

[xtask](final-xtask.log.gz) passed 587 tests with 15 ignored.
[Host checks](final-host.log.gz) passed. The other tree ran the
following commands.

    for t in test-trace-paired test-serial-rx-pressure test-child-spawn test-trace-cpu-pair; do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300

[Paired](trace-paired.log.gz), [RX](serial-rx-pressure.log.gz),
[ordinary](child-spawn.log.gz) and [CPU comparison](trace-cpu-pair.log.gz)
passed protocol checks. The CPU comparison missed cost targets.

[Clean pressure](parallel.log.gz) passed all three waves. The
[report and serial files](parallel.tar.gz) identify the same loader
and image as both injected runs. In that pressure tree after cleanup,
while the gate ran in the other tree, run the following.

    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

[All 30](series/timings.json) passed functional checks and deadline.
Eight passed direct costs, twelve batch and nine combined. Only
boots 13 and 20 met every limit. [Live](campaign.log.gz) and
[offline](offline.log.gz) qualification both failed the cost gate.
[Replay instructions](../trace-pump/README.md) apply with evidence
pointing here. Timing samples and auxiliary reports matched after
excluding replay and result metadata.

In 17 boots the traced direct path through IPC alone already exceeded
at least one strict limit against the full plain measurement. Removing
all post-return time while holding these observations fixed could
not rescue those boots. This lower bound does not predict a schedule
after changing the system. Reproduce from this directory with jq.

    jq '[.samples[] | .boot as $b | .publication |
      select(.direct_components[1].ipc_p99 * 10 >= 11 * .baseline_p99 or
             .direct_components[1].ipc_median * 95 >= 100 * .baseline_median) |
      $b] | length' series/timings.json

[Gate](gate.log.gz) passed 47 checks including two-guest routing and durable reconciliation.
