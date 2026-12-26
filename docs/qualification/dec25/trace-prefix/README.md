# Trace deadline evidence and requester refill limits

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Experiment criteria](criteria.txt) · [Environment](../../runbook.md)

## Deadline attribution

The paired producer in tests/child-spawn/parent_pd.c waits for the
collector tail before advancing. A timeout in generation g requires
both the peer and batch lines for each generation through g−1 before
the producer failure marker. The current generation may still be in
flight. The host reader now checks that lower bound alongside order,
content, upper bounds and the launcher verdict. It retains historical
drain failures without a numeric generation as unattributed failures.
This changes diagnostic attribution only. A truncated log remains a
failed launch, even if the missing record was lost in transport.

Run `cargo test --offline --locked -p xtask --lib deadline`.
[Three tests failed before the fix](before.log.gz) and
[all 11 passed afterward](after.log.gz). These tests mutate copies of
real logs, including the case where a prior batch arrives too late.

For a full replay, use a fresh directory and the [archived series](../trace-idle/series).

    work=$(mktemp -d)
    a=docs/qualification/dec25/trace-idle/series
    for i in $(seq 1 30); do
        gzip -dc "$a/$i.log.gz" > "$work/$i.log"
        cp "$a/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" timeout 240 taskset -c 24-27 make qualification-trace-paired
    sed -i '/batch 041 /d' "$work/25.log"
    AOS_TRACE_REPLAY="$work" timeout 240 taskset -c 24-27 make qualification-trace-paired

Both commands returned 2 as expected. [Original replay](offline.tar.gz)
retained all nine deadline failures. images.json matched byte for byte
and timings.json matched after removing the replay flag. Boot 25
reported generation 42, untraced, 71,185,011 ticks. The [damaged
copy](damaged.tar.gz) reported only a process failure and the new log
digest for boot 25. Neither replay adds boots to the campaign.

## Refill comparison

Use two disposable trees at f03eda3e, the [previous setup](../trace-core/README.md)
and the same Linux i9-14900KF host with QEMU 10.2.1 and SDK
2.3.1-agentos-e60776ac-cr2. In one tree apply the [56 extra refill
patch](../trace-core/irq.patch.gz), in the other the [zero extra refill
patch](zero.patch.gz), with `gzip -dc FILE | patch -p1`. Both bind the
serial IRQ budget and give the requester 500 µs per 12.5 ms with
unchanged scheduling context size. Each pair uses a single staged
image for two Arm virt TCG boots, one CPU and 2 GiB each. No guest OS.
The host was shared, including host compilation during the experiment.

Run zero-1, full-1, full-2, zero-2, zero-3, full-3 in order. Set order
to a76-first for both second pairs and a57-first otherwise. Run RX
pressure in the zero tree after all comparisons.

    timeout -k 15 770 taskset -c 8,10,12,14 make -j4 test-trace-cpu-pair TRACE_CPU_ORDER="$order" QEMU_TEST_TIMEOUT=300
    timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

All 12 protocol checks passed. Serial digests matched the stored logs
and each profile had a single loader and image hash pair across its
three runs. Only 2/6 full and 0/6 zero boots met every cost target.
Both profiles fail the adoption criterion. Keep the existing schedule.
A shared host, changing baseline times and three pairs per setting
limit causal conclusions. These QEMU comparisons do not qualify a
physical CPU or count toward a new 30-boot series.

Values below are percent median rate loss / p99 latency increase,
rounded for display. Targets are strictly below 5% / 10% respectively
for every scope using unrounded values.

|Report|CPU|Direct|Batch|Combined|
|---|---|---:|---:|---:|
|[zero-1](zero-1/report.json)|cortex-a57|-8.38 / 91.5|7.3 / -0.43|12.89 / -0.47|
|[zero-1](zero-1/report.json)|cortex-a76|2.42 / 91.97|-12.49 / 5.03|-11.21 / 5.06|
|[full-1](full-1/report.json)|cortex-a57|1.26 / 1.17|0.57 / -8.51|0.41 / -7.8|
|[full-1](full-1/report.json)|cortex-a76|5.12 / -0.15|0.72 / 24.84|0.75 / 20.69|
|[full-2](full-2/report.json)|cortex-a76|1.26 / 0.58|1.04 / 0.33|0.99 / 0.29|
|[full-2](full-2/report.json)|cortex-a57|5.2 / -2.27|0.54 / -12.09|0.71 / -12.09|
|[zero-2](zero-2/report.json)|cortex-a76|10.52 / 0.89|0.38 / 6.31|0.33 / 6.31|
|[zero-2](zero-2/report.json)|cortex-a57|2.77 / 98.43|0.34 / -6.68|0.35 / 0.13|
|[zero-3](zero-3/report.json)|cortex-a57|3.81 / 0.81|32.17 / -31.31|0.63 / -31.32|
|[zero-3](zero-3/report.json)|cortex-a76|9.64 / -0.9|-27.59 / 6.06|-16.95 / 8.48|
|[full-3](full-3/report.json)|cortex-a57|84.63 / 0.3|4.91 / -2.9|7.58 / -0.64|
|[full-3](full-3/report.json)|cortex-a76|65.33 / 272.27|-8.05 / -26.09|-6.86 / -27.82|

[RX pressure](zero-rx.log.gz) passed. After restoring both trees to
the ordinary OS configuration, [Rust](final-xtask.log.gz) reported
578 passes including the filtered subprocess and 15 ignored.
[Host tests](final-host.log.gz) passed. Run with the diagnostic changes
and without either experimental patch.

    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300

No production scheduling change or new OS gate claim follows from
these tests. The last full gate is recorded in [trace-core](../trace-core/README.md).
