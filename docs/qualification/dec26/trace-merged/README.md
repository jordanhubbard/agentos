# Cached labels with aligned log scanning

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Trial patch](merged.patch.gz) ·
[Paired boots](paired/)

The experiment combines [private label caching](../trace-tags/) with
[printable word scanning](../trace-scan/). A trusted label belongs to
one registered producer. When a prefetched word contains a newline at
the end of a four-record turn, its unconsumed bytes belong to that
producer too. Another producer can reuse the UART transfer page before
the first one resumes. Each line still requires one checked WRITE.

## Interleaving test

[Host regression](../../../../tests/platform/test_log_serial.c) exercises
two simultaneous producers over three turns each. Both start at every
offset in opposite order. Check the exact 18 tagged writes, sanitized
control bytes, byte count, order and final cursors. The real collector
and serial dispatcher run in a host process with UART capture.
This does not exercise seL4 mappings or prove concurrency safety.

Replacing the two private prefetched words with [one shared word](shared.patch.gz)
in the experiment [passed the previous suite](shared-before.log.gz).
The new test [caught the corrupt stream](shared-test_log_serial.log.gz).
This was a deliberately introduced flaw, not an observed production leak.
Removing the DEL check separately failed with [GCC](fault-gcc.log.gz)
and [Clang](fault-clang.log.gz). Both the original collector
([GCC](stock-gcc.log.gz), [Clang](stock-clang.log.gz)) and the combined one
([GCC](merged-gcc.log.gz), [Clang](merged-clang.log.gz)) passed with
address and undefined behavior sanitizers.

## Reproduction

Use a disposable checkout, [lab prerequisites](../../runbook.md), Clang
21.1.8, Microkit 2.3.1-agentos-e60776ac-cr2 four-board SDK, QEMU Arm virt
with one Cortex-A57 TCG vCPU. Set PROOF to this directory's absolute path.
The stock collector is from 7137010f. Apply the trial patch for merged
and reverse it for stock in the same build directory. The target remained
fixed within each group. The updated host tests can run separately.

    gzip -dc "$PROOF/merged.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-log-rings QEMU_TEST_TIMEOUT=300

Repeat the paired command and digest once per row in table order.
For sanitizer tests select the original or combined collector, or
apply one fault to the combined collector using shared.patch.gz or
[the DEL patch](../trace-scan/unchecked-del.patch) with patch -p1.
For the previous test only, extract tests/platform/test_log_serial.c
from 7137010f into the same directory before compiling.

    work=$(mktemp -d)
    for cc in gcc clang; do
        "$cc" -O2 -g -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include \
          -I platform/include -pthread -fno-strict-aliasing -fsanitize=address,undefined \
          -fno-sanitize-recover=all tests/platform/test_log_serial.c \
          tests/platform/log_serial_driver.c -o "$work/$cc"
        timeout -k 3 45 "$work/$cc"
    done

## Measurements

Each cell gives median rate loss / p99 latency increase in percent.
All scopes must be strictly below 5 / 10. The last column is the
longest publication through drain interval in 62.5 MHz guest ticks.
The counter includes descheduling on the shared Linux host, which
also ran host checks. These are emulator results.

| Boot | Direct | Batch | Combined | Maximum drain |
|---|---:|---:|---:|---:|
| stock-1 | 11.84 / 3.44 | 2.96 / 25.45 | 2.90 / 47.80 | 24919669 |
| merged-1 | -5.97 / -0.42 | 0.11 / 17.61 | 1.16 / 17.61 | 22018207 |
| merged-2 | 4.66 / 4.51 | -17.51 / -2.83 | 5.54 / -46.57 | 6619929 |
| stock-2 | -0.30 / -3.62 | 83.21 / 1.60 | 81.89 / 76.80 | 6202322 |
| stock-3 | 1.05 / -97.60 | 3.84 / 2.56 | 4.53 / -36.52 | 6185996 |
| merged-3 | 6.10 / -98.10 | 55.79 / 2.42 | 11.96 / 2.48 | 5381833 |

All six ran 100 generations and met the one-second drain deadline.
One stock boot and zero trial boots passed all six costs. The second
trial passed the individual and batch limits but missed combined
median loss. Combining observations by generation before computing
the median is different from adding the two medians. No aggregate
campaign or production collector change follows from these results.

Run `make qualification-trace-merged-replay` on the evidence checkout.
The [reader](replay.log.gz) recomputes costs and checks identities,
schedule, ordered trace decisions, pressure and recovery. It can pass
with a failing cost verdict. Substituting the stock-1 log and hash for
merged-1 in a copy of paired/ [failed](swap.log.gz) with SCHED_WORK
set to the copy's parent. The trial also passed the [Arm QEMU ring
test](rings.log.gz), including denial of legacy access and recovery
after loss. This targeted trial used the original host launcher.
The committed changes affect host tests and replay only.

[Host suite](host.log.gz) · [xtask](xtask.log.gz) ·
[Exact](exact-replay.log.gz) · [Labels](tags-replay.log.gz) ·
[Scan](scan-replay.log.gz)
