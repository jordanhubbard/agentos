# Two serial records per write under pool pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Tools and base](versions.txt) ·
[Boot sequence](order.txt) · [Private experiment](experiment.patch.gz)

## What changed

The production collector still emits each line separately. The retained
host bridge now drives the PL011 full flag while the real driver polls
it. At each of 319 possible incomplete prefixes of a maximum tagged
transfer the test checks BUSY, the accepted length, a second message
blocked by the failed loss notice, and exact bytes after recovery.
A second test stalls across a direct event and its 64 ordered decisions,
including the boundary between them. One or two messages must be
reported unconfirmed depending on whether the first newline reached
the byte sink. There is no retry of a confirmed prefix. The host
supplies UART flags and captures output. This cannot qualify a physical
FIFO or measure a physical stall deadline.

The private trial combines the [shared STATUS call](../../dec27/trace-call/)
and a two-record collector. Within a four-record turn, if the snapshot
remainder fits in the transfer slot and cannot fill a private line, the
collector looks for one more complete line. It tags both records, reads
each byte once, keeps fragments private and accounts for both lines on
a short write. It signals once per pair as before. Both modes retain
all STATUS reply checks. The experiment cannot isolate the effect of
the two changes from one another.

## Host evidence

Both [stock](base-clang-plain.gz) and [candidate](twin-clang-plain.gz)
passed GCC and Clang address and undefined behavior sanitizers in both
plain and configured-ring builds. Only expected WRITE counts change
in the [experimental host suite](paired-counts.patch.gz). Earlier host
checks with synthetic receipts are separate from these flag-driven
tests.

The [thread CPU benchmark](ns.txt) verifies exact output for 250,000
pairs after 1,000 warmups. Each candidate pair took one WRITE instead
of two. Median CPU time fell from 184.79 to 178.86 ms with Clang and
203.29 to 199.46 ms with GCC. These numbers exclude seL4, scheduling,
real UART waits and the direct producer.

## Input control

The [first series](initial/order.txt) is excluded in full. During
stock-3 a [host hook edit](initial/changed-input.patch.gz) changed the
image hash. The complete sequence was repeated with the final source.
The guest compilation used Ubuntu Clang 21.1.8 per ELF .comment.
An [initial manual build](driver-path-mismatch.txt) used Clang 23 from
the shell path and differed from the guest object. With /usr/bin/clang
the [text and relocation disassembly](driver.txt) match for the original
driver, final driver and actual stock object. The full image hashes
differ from prior campaigns. Do not pool their timings.

## QEMU results

One Cortex-A57 TCG vCPU on Arm virt ran 100 generations per boot.
Each of requester, serial service and collector had 2 ms per 50 ms.
The 62.5 MHz guest counter includes descheduling. These are pilot
measurements on a shared host. Other compilation and host checks
overlapped some runs on separate CPUs.

Each cell shows median rate loss / p99 increase in percent against the
plain arm of the same boot. Negative means faster. The limits are
strictly below 5 / 10. The [replay](replay.gz) validates the captures.
It does not turn a cost failure into a pass.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| stock-1 | 33.56 / 1092.43 | 46.81 / −16.88 | 46.75 / −16.73 |
| twin-1 | −7.27 / 1412.52 | 2.82 / 20.34 | 2.90 / 21.27 |
| twin-2 | 7.38 / 1112.03 | −5.24 / 34.40 | −4.44 / 34.39 |
| stock-2 | −9.59 / −96.21 | 34.29 / 1.01 | 34.31 / −13.96 |
| stock-3 | −31.74 / 1.59 | 32.45 / 24.31 | 32.18 / 24.34 |
| twin-3 | −11.53 / 3.56 | 2.87 / 45.23 | 3.03 / 46.43 |

All 600 generations passed the deadline and protocol checks. The longest
direct-through-drain time was 31,364,557 ticks (501.83 ms). The separate
[RX pressure boot](paired/rx.log.gz) also passed. Replacing the third
stock capture with its initial counterpart [failed replay](reject.gz)
on image identity as required.

All three trials passed the batch rate check and missed batch p99.
The first two also missed direct p99 by IPC return. In those two boots
the plain direct p99 was 197,703 and 211,980 ticks, compared with
2,850,629 ticks in the third. The comparison cannot establish that the
collector caused the direct misses. Keep stock. No new 30-boot run.

## Reproduction

Use the [lab environment](../../runbook.md), [versions](versions.txt)
and a clean private checkout at the commit containing this report.
Set D to this directory's absolute path. Use the exact [order](order.txt).
Apply the experiment patch for twin and RX only and reverse it for stock.
Use the original checkout without the patch for offline replay.

```sh
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
make -j1 GUEST_OS=none qualification-trace-twin-replay $(cat "$D/targets.txt")
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 16-25 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 16-25 cargo test --locked --offline -p xtask
```

For each host variant use a clean checkout and a fresh temporary directory.
For twin only, apply both patches and adjust the WRITE count assertion
in a copy of the benchmark. Preserve the output comparison.

```sh
tmp=$(mktemp -d)
cp docs/qualification/dec25/trace-one-pass/pairs.c "$tmp/"
if test "$variant" = twin; then
    gzip -dc "$D/experiment.patch.gz" | git apply
    gzip -dc "$D/paired-counts.patch.gz" | git apply
    sed -i 's/write_calls == 2 \* count/write_calls == count/' "$tmp/pairs.c"
fi
for cc in clang gcc; do
    flags="-O2 -DAGENTOS_TEST_HOST -iquote . -iquote kernel/agentos-root-task/include -I platform/include -pthread -fno-strict-aliasing"
    for config in "" -DTEST_CONFIGURED_RINGS; do
        "$cc" $flags $config -fsanitize=address,undefined -fno-sanitize-recover=all \
            tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o "$tmp/test"
        timeout 60 taskset -c 24-27 "$tmp/test"
    done
    "$cc" $flags "$tmp/pairs.c" tests/platform/log_serial_driver.c -o "$tmp/$cc-pairs"
    timeout 60 taskset -c 24-27 "$tmp/$cc-pairs"
done
```

The [final host suite](host.gz) passed including 690 Rust tests with
86 ignored. The replay command ran 35 Rust checks and reproduced the
expected cost failure of the archived 30-boot shared STATUS campaign.
The retained driver edit is confined to the host flag path. These
focused tests make no new OS qualification claim. No general OS gate
was run for this host change.
