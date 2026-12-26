# Sanitize complete ring lines directly in the collector slot

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Campaign criteria](series.txt)

## Change and limits

The [drain](../../../../services/log-drain/log_drain.c) used to sanitize
each byte into a private buffer, then scan and copy the line into the
tagged serial message. On a ready channel the collector now writes the
configured tag, sanitizes each producer byte once into the slot, adds
the newline and submits the exact length. The 255-byte payload bound
and four-record turn remain unchanged. Every complete record still
requires one synchronous WRITE and a checked acknowledgement.

A fragment at snapshot end is copied to private per-ring state before
another producer can use the slot. The next turn completes it privately.
Opening the channel, reporting an earlier loss or a tag too long to
reserve room for the maximum line also selects the private path.
The trusted driver can see staged data in the shared slot, including
fragments before submission. No producer gains a mapping or an endpoint.
See [trust model](../../../TCB.md).

## Host tests

The [serial test](../../../../tests/platform/test_log_serial.c) splits a
254-byte payload before every possible remaining suffix including just
the newline. A second producer emits a line between snapshots. The test
checks exact bytes, names, write counts and replacement of NUL, ESC and
DEL, including wrapped input. A separate failure truncates a completed
line's acknowledgement. The following partial line survives a loss
notice and the next full line returns to direct output. No duplicate
of the ambiguous line is allowed.

Both implementations passed the same checks including the concurrent
16,384-record stream and 65,025 length pairs. Use the updated host test
with either the original collector (ce464124) or this revision.
[GCC 15.2](new-gcc.log.gz) and [Clang 23](new-clang.log.gz) ran with
address and undefined behavior sanitizers. The initial checks used
repeated plain characters. The final checks added varying text and
control bytes. The production source was the same for both checks.

    "$cc" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
        -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include \
        -I platform/include -pthread -fno-strict-aliasing tests/platform/test_log_serial.c \
        tests/platform/log_serial_driver.c -o "$tmp/test"
    timeout 30 "$tmp/test"
    make test-host QEMU_TEST_TIMEOUT=300

The [host benchmark](pairs.c) appends two lines to a ring, drains it
through the serial dispatcher and verifies exact tagged output on each
iteration. Only the UART sink is substituted. Five timed runs per
compiler per version, in [recorded order](ns.txt), each used 250,000
pairs after 1,000 warmups. Median thread CPU time fell from 134.58
to 126.40 ms with GCC and 156.19 to 147.32 ms with Clang. This excludes
seL4 IPC, real UART behavior and guest scheduling.

    "$cc" -O2 -DAGENTOS_TEST_HOST -iquote . -iquote kernel/agentos-root-task/include \
        -I platform/include -pthread -fno-strict-aliasing "$evidence/pairs.c" \
        tests/platform/log_serial_driver.c -o "$tmp/pairs"
    taskset -c 6 "$tmp/pairs"

## Emulator checks

Use two configured trees on a shared Linux i9-14900KF with QEMU 10.2.1,
Microkit 2.3.1-agentos-e60776ac-cr2 release and the ordinary single
Cortex-A57 virt pressure profile. Set evidence to this report's absolute
directory and tmp to an empty scratch directory for the host checks.
Leave AOS_TRACE_BATCH and AOS_TRACE_REPLAY unset. The two groups ran
concurrently with overlapping physical cores and other host activity.

    for t in test-log-rings test-log-fairness test-serial-rx-pressure; do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

    for t in test-log-isolation test-log-collector-fault; do
        timeout -k 15 580 taskset -c 1,3,5,7,9,11,13,15 make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300

[Ring service](log-rings.log.gz), [fairness](log-fairness.log.gz),
[RX pressure](serial-rx-pressure.log.gz), [isolation](log-isolation.log.gz)
and [collector fault](log-collector-fault.log.gz) all passed.

[Final host checks](final-host.log.gz) passed. The [30-boot campaign](campaign.log.gz)
returned 2 for M3 cost. All 30 ordinary boots passed functional, schedule
and deadline checks. The [timings](series/timings.json) show eight direct,
nine batch and eleven combined passes. Only boots 3 and 13 passed all
six limits. The previous [request encoding campaign](../trace-slot-request/README.md)
had three joint passes. No reliable guest speedup was demonstrated.

[IPC timing before publication](series/before-publication.json) missed
a limit with the original labels on 13 of the 22 direct misses. The
first-position median exceeded the second on 29 boots. The collector
does not execute synchronously as part of the direct ring append.
Elapsed timings include scheduling delays and cannot by themselves
identify the source of variance.

[Offline replay](offline.log.gz) reproduced the cost failure. Apart from
elapsed result metadata and the replay flag, the diagnostics and timing
data matched. Use the same evidence directory to reproduce.

    work=$(mktemp -d)
    for i in $(seq 1 30); do
        gzip -dc "$evidence/series/$i.log.gz" > "$work/$i.log"
        cp "$evidence/series/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" make qualification-trace-paired

[Full gate](gate.log.gz) exited zero with 27 Arm virt, ten RISC-V virt
and ten x86_64_generic checks including two-guest routing and durable
reconciliation. The gate ran the same collector source and original
fragment test. The expanded control-byte assertions ran separately in
the final host suite and both sanitizer builds. No hardware claims.
