# Staging tagged lines in the serial transfer slot

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Timings](data.jsonl) · [Rust replay](../../../../xtask/src/qualification/trace_syscalls.rs)

## Design and decision

The [previous collector](../trace-retry/README.md) built a pair of
lines on the stack, then measured and copied the string to shared memory.
The [candidate](slot.patch) formats directly into the collector's existing
serial transfer slot. The active serial service, message format, scheduling,
endpoint grants, pressure and producer workload are unchanged.

The single collector processes one ring snapshot at a time. It keeps
the length and split in private state, never reading the shared slot to
make a decision. It submits at most two tagged lines from that producer,
waits synchronously for a receipt and flushes remaining bytes before
publishing the tail. A line longer than 256 bytes including the tag
uses the ordinary chunk writer. If the second line would overflow, the
first is submitted before touching the slot again. Existing loss reports
take precedence. A valid partial receipt covering the first line leaves
one message unconfirmed. A shorter or ambiguous receipt leaves both
unconfirmed. No retransmission occurs.

All boots completed the protocol within the deadline. No boot met all
cost limits. Keep the ordinary collector and reject this candidate
before a 30-boot campaign. Each cell shows median rate loss / p99
increase in percent using the 62.5 MHz guest counter.

|Boot|Individual|Batch|Combined|
|---|---:|---:|---:|
|[slot-1](slot-1.log.gz)|-0.76 / 149.33|-1.69 / 41.57|-1.26 / 41.94|
|[slot-2](slot-2.log.gz)|5.54 / 749.07|-4.50 / 0.27|-4.57 / 0.30|
|[slot-3](slot-3.log.gz)|8.05 / 132.82|-0.68 / 48.88|-0.71 / 48.74|

The traced individual p99 sample in boot one spent 768,947 of 798,126
ticks between return and publication. In boots two and three the IPC
portion accounted for 2,646,460 of 2,646,655 and 40,296 of 40,508
ticks respectively. The collector is woken later, during the batch.
Optimizing its formatting alone cannot remove those direct IPC stalls.
Timing includes preemption. The samples cannot isolate instruction cost.

## Validation

[Host regression](../../../../tests/platform/test_log_serial.c) sends
all 65,025 pairs of payload lengths 0 through 254 through the real
serial dispatcher. It checks exact tags, payload bytes, delimiters,
tail advancement across wrap and unchanged bytes outside the nonzero
slot's write region. The UART byte sink is a host capture function.
[Additional lab tests](dispatcher.patch) check odd flush, truncated
acknowledgment and BUSY replies with every prefix from zero through
one beyond the pair. The BUSY injection alters only the reply and
tests loss accounting and recovery. [Dispatcher](dispatcher.log) and
[sanitizer](sanitizer.log) passed. The first optimized sanitizer build
used -I and conflicted with the system fwrite_unlocked declaration.
Using -idirafter for the target headers fixed that build.

The candidate passed [log ring checks](test-log-rings.log.gz),
[three client fault probes](test-log-isolation.log.gz) and
[collector config write fault](test-log-collector-fault.log.gz).
After the collector fault the client reported a retained full ring
and 32 drops on three inspections. This exercises bounded failure
and independent inspection. It does not demonstrate collector restart.

## Reproduce

Use a private checkout of f8b198fd8a with the [paired setup](../trace-paired/README.md#procedures),
[qualification lock](../trace-capacity/qualification.lock) as Cargo.lock
and [base sources](base.gz). Set PROOF to this directory in the new
revision. SDK v0.8.0, QEMU 10.2.1 TCG, single Arm virt Cortex-A57.

```sh
set -eu
ulimit -c 0
unset AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/slot.patch"
for n in 1 2 3; do
    timeout -k 20 540 taskset -c 4-7 make test-trace-paired QEMU_TEST_TIMEOUT=300 >"slot-$n.log" 2>&1
done
cp "$PROOF/../../../../tests/platform/test_log_serial.c" tests/platform/
git apply "$PROOF/dispatcher.patch"
gcc -O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -DAGENTOS_TEST_HOST \
    -idirafter kernel/agentos-root-task/include tests/platform/test_log_serial.c \
    tests/platform/log_serial_driver.c -o ./check-slot
./check-slot
for target in test-log-rings test-log-isolation test-log-collector-fault; do
    timeout -k 20 1100 taskset -c 4-7 make "$target" QEMU_TEST_TIMEOUT=300
done
```

On the [unpatched revision with new tests](host.gz), [make test-host](host.log.gz)
passed. [cargo test --locked --offline -p xtask](xtask.log.gz)
passed 499 with 10 ignored. The paired_uart_variants replay checks
recorded identities, all nine timing objects and release exclusion.
No production OS changes, full gate result or physical qualification
are claimed by these experiments.
