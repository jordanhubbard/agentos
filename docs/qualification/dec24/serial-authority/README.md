# Arm PL011 input and baud grants

[Issue 504](https://github.com/jordanhubbard/agentos/issues/504) ·
[Page layout and shared commands](../serial-pages/README.md) ·
[Acceptance](../../acceptance.md)

The root-built policy page at 0x2b100000 is read-only in the driver.
Its three masks identify provisioned callers, input subscribers and baud
administrators by descriptor index. A slot inherits its owner's grants at
open. Reopening clears counts and resets both permissions. Denied requests
return SEL4_ERR_FORBIDDEN and a four-byte SERIAL_ERR_DENIED. UART delivery
skips unauthorized slots before updating bytes, counters or error flags.

|Image and caller|RX|Configure|Probe|
|---|---|---|---|
|Ordinary child parent|Denied|Denied|[Valid requests on own slot](test-child-spawn.log)|
|IRQ image parent|Allowed|Denied|[Two IRQ bursts and independent page](test-serial-rx.log)|
|Contract runner|Allowed|Allowed|[Zero-limit read and 115200 baud](tap-3.log)|
|Root diagnostic and other writers|Denied|Denied|Policy review and [host dispatcher](corrected-unit.log)|

For the [old driver control](before.log), add just the parent configuration
probe to #503 with SERIAL_ERR_DENIED defined and run test-serial-rx.
It failed the authority assertion. The [first host fixture](test-log-ring-host.log)
also failed because the stalled transmitter test used the root identity
for configuration. Granting the synthetic test identity configuration
restored the busy-path test. Run make test-log-ring-host.

The [initial target transcript](run-tests.log) interleaved entropy output
inside assertion 7. The parser rejected it despite a passing summary.
The runner now submits short newline-terminated lines in one write.
Longer lines can split at the buffer boundary. No parser relaxation.
Repeat the following command three times on independent emulated boots.

    make run-tests BOARD=qemu_virt_aarch64 QEMU_TEST_TIMEOUT=300

[tap-1](tap-1.log), [tap-2](tap-2.log) and [tap-3](tap-3.log) each passed
16 service assertions. source.gz records the initial focused inputs before
the host fixture and TAP edits. final-source.gz records the combined inputs.
The first full gate in a separate checkout [lacked the historical fanout
fixtures](missing-fixtures.log). Restore the tracked trace-fanout directory
before running the gate. Run the remaining commands from the page report.
No new device frame or IRQ grant. These tests do not cover a physical board,
the x86 UART policy or access control on the separate guest console queues.

The [combined gate](final-gate.log.gz) passed 47 board checks, including
Ubuntu console I/O and two-guest VNET reconciliation. Optional RemoteOS SDL
was unavailable. [Host](final-host.log) and [Rust](final-xtask.log) tests
exited zero on the combined inputs. The latter reported 477 passes and
10 ignored across test binaries. The gate excludes the 30-boot cost test.

## Paired cost on the combined source

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
On a shared Linux host, QEMU 10.2.1 TCG, one Arm virt vCPU and SDK 0.8.0,
run the following with a private build tree and the guest inputs from
the [lab setup](../../runbook.md). The live job used CPUs 24–27.
Other QEMU jobs ran concurrently. No CPU exclusivity or causal comparison
to the previous 11/30 result is implied.

    unset AOS_TRACE_REPLAY AOS_TRACE_PAIRED AOS_TRACE_BATCH AOS_SCHED_PROBE AOS_SCHED_OUT
    taskset -c 24-27 make qualification-trace-paired

All 30 boots passed workload, scheduling and [authority checks](series/authority.json).
Only **10/30** met all cost limits. The rate loss must be below 5% and p99
latency increase below 10% per boot. Descriptive medians across boots do
not determine acceptance. Same 62.5 MHz guest counter for both modes.

|Interval|Median rate loss|Median p99 change|Rate misses|p99 misses|Both limits met|
|---|---:|---:|---:|---:|---:|
|Direct|3.16%|1.30%|5|11|16/30|
|64 calls|0.75%|1.94%|1|9|21/30|
|Combined|0.71%|1.84%|1|9|21/30|

In the 11 direct p99 misses, at least 99.77% of the traced p99
sample elapsed through the IPC return. That interval includes scheduling.
It increased by at least 97,033 ticks compared with each control p99.
Validation and publication took at most 877 ticks on those samples.
The two ranks may involve different generations. These [phase timings](series/timings.json)
do not isolate driver CPU time or the cause of the scheduling variation.

Both [live](live.log) and [replay](offline.log) returned make status 2 for
the cost failure. Reproduce the comparison from the checkout root.

```sh
set -eu
src=docs/qualification/dec24/serial-authority/series
work=$(mktemp -d)
for rc in "$src"/*.rc
do
    n=$(basename "$rc" .rc)
    cp "$rc" "$work/"
    gzip -dc "$src/$n.log.gz" >"$work/$n.log"
done
status=0
AOS_TRACE_REPLAY="$work" make qualification-trace-paired >"$work/run.log" 2>&1 || status=$?
test "$status" = 2
dir=$(sed -n 's/^Qualification evidence: //p' "$work/run.log")
cmp "$dir/timings.json" "$src/offline.json"
cmp "$dir/authority.json" "$src/authority.json"
sed 's/"replay": true/"replay": false/' "$dir/timings.json" | cmp - "$src/timings.json"
```
