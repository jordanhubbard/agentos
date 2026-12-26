# Two Arm CPU models on the same QEMU board

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Private schedule criteria](reservation.txt)

## Scope and use

Run from the repository root with the [lab setup](../../runbook.md),
QEMU 10.2.1, SDK 2.3.1-agentos-e60776ac-cr2, Linux x86-64. These runs
used the shared i9-14900KF. Builds in separate working directories can
affect the observed times even with different affinity masks.

    make test-trace-cpu-pair QEMU_TEST_TIMEOUT=300
    make test-trace-cpu-pair TRACE_CPU_ORDER=a76-first QEMU_TEST_TIMEOUT=300

Each invocation stages one release loader and agentos.img. It boots a
single TCG CPU twice on Arm virt with 2 GiB RAM, once as Cortex-A57 and
once as Cortex-A76. It hashes both files again after each board exits
and aborts on a mismatch. The service clocks, 4% CPU reservations, pool
exhaustion, authority checks, idle STATUS fields, 100 generations of
paired calls and ordered batches and the one-second deadlines remain
in force. No guest OS is loaded. The report under the printed
_build/evidence/trace-cpu-* directory records each protocol result,
serial hash, timings or error. Read protocol_pass and costs_pass
separately. Make fails on a failed functional comparison. A performance
miss alone does not change the exit status.

This comparison does not produce the launch receipt required by the
ordinary A57 series. The series reader also rejects the diagnostic CPU
marker. Keep the [30-boot result](../trace-idle/README.md) separate.
Neither the Pi 5 board, its firmware, peripherals and interrupt routing
nor physical A76 throughput were tested. CPU model selection under TCG
does not measure the speed of real cores. In particular this is not an
SMP test or an Arm to x86 migration test.

## Observed CPU comparisons

[Initial A76 trial](trial.log.gz) on 4f2276f2 used a private substitution
of cortex-a76 for cortex-a57 in the non-KVM launcher. Its [command](trial.command)
identifies the CPU. It passed the protocol but missed combined rate
loss at 9.43%. This exploratory launch predates the distinct CPU marker
and is excluded from qualification.

The three subsequent pairs used the new selector. Each boot passed the
protocol. None met all six strict cost limits. Every row uses the same
loader and image hashes. Commands captured from the six running processes
are linked by PID. Compressed raw serial logs and QEMU stderr are stored
next to each JSON report. All six serial hashes were checked against
the archived logs. The marker rejection rule and extra host tests were
added during these runs. Neither changes board launch or timing.

Each cell is median rate loss % / p99 increase % against the plain
samples in that boot. The limits are strictly below 5% and 10%. Negative
entries indicate lower measured cost. These small pilots do not establish
an advantage for either CPU model.

|Report|Emulated CPU|Direct|Batch|Combined|
|---|---|---:|---:|---:|
|[1](first/report.json)|[A57](first-384909.cmd)|1.12 / 833.64|−50.18 / −2.84|−27.32 / −0.31|
|1|[A76](first-417528.cmd)|12.57 / 4874.91|44.77 / −1.75|45.06 / −1.14|
|[2](second/report.json)|[A76](second-447358.cmd)|8.36 / −64.56|13.36 / 1.05|8.98 / 1.08|
|2|[A57](second-474564.cmd)|5.40 / −20.94|15.33 / 2.19|18.42 / 2.16|
|[3](third/report.json)|[A57](third-502912.cmd)|1.16 / 4.34|2.20 / 10.25|2.03 / 9.07|
|3|[A76](third-529211.cmd)|6.52 / 430.33|−9.32 / −0.60|−28.24 / −0.61|

For the recorded runs the harness used three invocations in order.

    for order in a57-first a76-first a57-first; do
        timeout -k 15 770 taskset -c 8,10,12,14 make -j4 test-trace-cpu-pair TRACE_CPU_ORDER="$order" QEMU_TEST_TIMEOUT=300
    done

## Interrupted first boot

[Criteria](fault.txt) · [signal record](stop.txt) · [report](loss/report.json)
· [cleanup check](cleanup.txt). On a fresh A76-first comparison a
[Linux helper](stop-first.c) verified the command, the dedicated serial
path, both loader arguments and the first peer record. It sent SIGKILL via
pidfd only to that identifiable test process. The harness recorded the
failed A76 boot, then the A57 boot succeeded on the same inputs. Make
returned 2. Both process IDs and the private staging directory containing
the CC socket disappeared. This covers emulator loss, not physical host
failure or crash recovery.

To reproduce on Linux use only a disposable test run. Compile with
`cc -Wall -Wextra -Werror -std=c11 docs/qualification/dec25/trace-core/stop-first.c -o _build/stop-first`.
Start the A76-first command above. After peer 001 appears in cortex-a76.log
run `_build/stop-first PID ABSOLUTE_SERIAL_LOG_PATH` using the first
QEMU PID from that run and its private cortex-a76.log path.

## Private scheduling trials

Eight late deliveries in the [previous A57 series](../trace-idle/README.md)
had already expired before collector signaling. The older
[1 ms requester with an IRQ-bound serial context](../trace-irq-window/README.md)
met all cost limits once in three A57 trials. These experiments keep
the seL4 scheduling context binding to the PL011 interrupt notification.
They shorten the requester period again at 4%, keeping both service
contexts at 2 ms per 50 ms. Each retains maximum extra refills. The
root reports the new reservation, priorities and binding. The lab
reader checks those records. A binding alone cannot identify the
budget charged for every IPC.

### 500 µs per 12.5 ms

[Patch](irq.patch.gz) · [RX pressure](rxirq.log.gz). All six boots
passed the protocol and four met all costs. The separate A57 RX test
passed the ordered input, overflow, malformed frame and recovery checks.
The second A57 and third A76 missed cost limits. Retain the ordinary
configuration.

|Report|CPU|Direct|Batch|Combined|
|---|---|---:|---:|---:|
|[1](irq-1/report.json)|A57|2.27 / −1.79|0.78 / −0.14|0.80 / −6.41|
|1|A76|4.16 / −4.29|0.53 / 5.73|0.77 / 3.18|
|[2](irq-2/report.json)|A76|1.47 / 0.56|0.79 / 0.51|0.82 / 0.51|
|2|A57|−1.17 / 53.44|−7.00 / 30.23|−12.31 / 27.73|
|[3](irq-3/report.json)|A57|1.25 / 1.20|1.20 / −28.25|1.06 / −28.09|
|3|A76|2.90 / −4.05|6.15 / 33.79|1.45 / 41.76|

For each variant use a fresh disposable checkout of this change.
Set variant to irq or small. Neither belongs in the ordinary series.

    gzip -dc "docs/qualification/dec25/trace-core/$variant.patch.gz" | patch -p1
    for order in a57-first a76-first a57-first; do
        timeout -k 15 770 taskset -c 8,10,12,14 make -j4 test-trace-cpu-pair TRACE_CPU_ORDER="$order" QEMU_TEST_TIMEOUT=300
    done
    timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

### 250 µs per 6.25 ms

[Criteria](small.txt) · [Patch](small.patch.gz) · [RX pressure](rxsmall.log.gz).
All six boots and the separate RX test passed the protocol. Only the
second A57 met all costs. None of the three schedules met both cost
limits on every scope on all six boots. Do not adopt either private
binding. The host was shared, the profiles ran sequentially and both
IRQ experiments change binding and cadence relative to the default.
These results cannot isolate the effect of either change.

|Report|CPU|Direct|Batch|Combined|
|---|---|---:|---:|---:|
|[1](small-1/report.json)|A57|7.19 / −0.78|0.55 / 1.51|11.82 / −4.42|
|1|A76|24.31 / −5.72|5.34 / 12.46|9.02 / 10.89|
|[2](small-2/report.json)|A76|46.65 / 241.29|−4.47 / −29.14|−2.05 / −29.53|
|2|A57|−28.92 / −11.60|−5.20 / −1.80|−5.03 / −1.80|
|[3](small-3/report.json)|A57|2.30 / 109.77|−14.22 / −3.88|−14.24 / −0.78|
|3|A76|4.52 / −31.02|−11.69 / 26.08|−6.45 / 31.77|

The IRQ profiles each had a distinct system image. Within each profile
all paired runs had matching hashes. The serial logs confirmed each
post-bind record. The [standard host tests](final-host.log.gz) passed.
[Rust](final-xtask.log.gz) reported 578 passes including the filtered
subprocess and 15 ignored.

    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300

The [full regression gate](gate.log.gz) passed 47 board checks on the
ordinary settings. It does not include or replace the cost campaign.
