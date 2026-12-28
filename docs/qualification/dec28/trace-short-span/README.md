# Five-byte direct events and in-place batch decisions

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Toolchain and base](versions.txt) ·
[Trial patch](pilot.patch.gz) · [Boot order](order.txt) · [Replay](replay.gz)

**Retain the stock producer and collector.** Both variants completed
all 300 generations each. Every experimental boot exceeded the batch
throughput limit. Neither variant passed all six measurements in any
boot. The cost gate remains open. No new 30-boot campaign was run.

## Cost experiment

The trial combines [short direct records](../../dec26/trace-short-direct/)
with [batch reservation](../../dec24/trace-span/). The collector expands
a five-byte event for the test producer. The requester reserves a
contiguous 75-byte range after the traced batch starts. It stores each
decision there after validating its STATUS reply, then publishes the
head with release ordering and signals once for both events. A wrapped
or unavailable range falls back to the original append. The consumer
must respect the published head. A reader with access to the shared
page can inspect unfinished bytes. This experiment adds no mapping.

The [GCC](gcc.gz) and [Clang](clang.gz) host checks exercised reservation
boundaries, partial and wrapped appends, loss accounting, record splits
and producer identity with undefined behavior sanitization. QEMU used
one Arm Cortex-A57 TCG vCPU on virt, active reservations of 2 ms per
50 ms and a 62.5 MHz guest counter. Each boot includes 100 generations
of one direct call and 64 batch calls per arm. Service decisions, pool
pressure, one-second drain deadline, stall, loss and recovery checks
remain enabled. The candidate [RX boot](paired/rx.log.gz) passed.

Entries are median rate loss / p99 increase in percent relative to the
same boot's plain arm. Each limit is strict at 5 / 10. Negative values
favor the traced arm. The host was shared and some host checks ran on
other CPUs. These measurements include off-CPU time.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[stock-1](paired/stock-1.log.gz)|-1.67 / 5906.60|0.34 / 22.84|0.34 / 22.82|
|[span-1](paired/span-1.log.gz)|-10.74 / 2607.07|48.10 / 22.37|47.93 / 22.36|
|[span-2](paired/span-2.log.gz)|0.07 / 919.79|79.80 / 94.96|78.66 / 94.92|
|[stock-2](paired/stock-2.log.gz)|4.72 / -93.50|0.42 / 49.16|0.42 / 22.19|
|[stock-3](paired/stock-3.log.gz)|9.00 / 600.38|0.01 / -38.18|0.55 / -21.75|
|[span-3](paired/span-3.log.gz)|8.05 / -3.93|45.21 / 2.00|45.14 / 15.57|

The [replay](replay.gz) finds five direct samples already at or above
the latency cutoff by IPC return in span-1, and four in span-2. Two
such samples suffice to miss p99. In span-3 the median rate already
missed by return. Deleting all subsequent direct work while holding
those observations fixed cannot rescue any of these boots. Stock-1
also illustrates denominator sensitivity. Its plain p99 was 50,374
ticks. The traced p99 sample spent 60,824 ticks through IPC return and
2,964,942 thereafter. Neither interval isolates CPU instruction cost.
The measured batch regression does not establish its cause.

## Delegation evidence

[The parent](../../../../tests/child-spawn/parent_pd.c) checks a single
child with one notification and one frame, total two, no truncation and
no saturation. It then formats the ledger and reports success. The
[reader](../../../../xtask/src/cmd_test.rs) previously accepted all
[ten inconsistent reports](before.gz), including a second protection
domain, missing or incorrect totals, swapped rows and nonzero loss
counters. It now requires the heading, complete row and counters in
order between validation and the final verdict. An independent root
fault message may still arrive between rows. This validates a serial
self-report. seL4 exposes no general capability enumeration here.

The [same mutation test](after.gz) passed after the fix. All 31
[prior targets](targets.txt) passed [consistency replay](regress.gz).
Replaying failures checks that their verdicts still reproduce.
The [new replay](replay.gz) pins both paired images and the RX image,
and rechecks the preceding loop experiment. The [xtask suite](tests.gz)
passed 686 tests with 77 ignored.

## Reproduction

Use the four-board SDK in versions.txt. Set PROOF to this directory's
absolute path. In a disposable checkout of the base, apply only the
decompressed ledger-test.patch.gz to reproduce the old reader failure
with the filtered cargo command below. Use the current tree for the
positive regression. For live timing, apply the decompressed pilot.patch.gz
with git apply in a separate checkout. Follow order.txt. Use the stock
tree for stock runs and the patched tree for span and RX. The live
checker was tightened during the run. All archived serial streams were
rechecked by the final reader. Host timing values will vary.

```sh
# Experimental checkout only
for c in gcc clang
do
    make GUEST_OS=none test-log-ring-host BUILD_TMP_DIR="$(mktemp -d)" \
        CC="$c -DAGENTOS_TRACE_PAIRED -fsanitize=undefined -fno-sanitize-recover=all"
done
# Each paired boot in the corresponding checkout, then RX on the candidate
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

# Current tree
cargo test --locked --offline -p xtask --lib current_authority_must_be_in_the_serial_stream
make -j1 GUEST_OS=none qualification-trace-short-span-replay $(cat "$PROOF/targets.txt")
cargo test --locked --offline -p xtask
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make -j1 test-child-spawn test-child-late-write QEMU_TEST_TIMEOUT=300
```

The [host suite](host.gz), [withheld read](test-child-spawn.gz)
and [revoked write](test-child-late-write.gz) passed after removing
the experimental patch. Both fault runs used the revised live reader
on QEMU Arm virt. No physical run or kernel proof was performed.
