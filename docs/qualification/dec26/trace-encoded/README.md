# Encoding STATUS before returning to the PL011 receive loop

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Arm runs](paired/)

## Which calls exceed the limit?

For each 100-generation boot the direct latency gate uses the second
largest traced duration and requires it to be strictly below 110%
of the second largest plain duration. Replay now identifies the
individual generations that already crossed that threshold by STATUS
return, and those that first crossed it after return. It uses the
same plain **whole-operation** p99 in both comparisons. The two sets
are disjoint. Two crossings in the first set suffice to miss the limit
even if every subsequent publication took zero ticks and everything
else stayed as measured. [Tests](unit.log.gz) cover exact ties, a single
maximum, mismatched ranks, width, invalid order and missing rows.

In [105 archived pilot records](archive.txt), 31 missed direct p99.
In 30 of those, at least two calls already exceeded or equalled the
cutoff at return. The exception was tune-1. Generation 20 crossed by
return and generation 15 crossed afterwards. These counts describe
the retained experiments, including their controls and different
schedules. They are neither a new campaign nor an estimate of the
probability of failure. A counter interval includes time descheduled,
the requester, kernel, driver and reply checks. It cannot attribute
time to any one of them.

Recreate the archive extract on a clean checkout with the pinned
offline Rust dependencies. Use an empty directory for logs.

```sh
set -eu
work=$(mktemp -d)
for name in quick mid duo blend tags scan joint edges pack blocks tune reset merged dense idle fixed exact
do
  make "qualification-trace-$name-replay" >"$work/$name.log" 2>&1
done
(cd "$work" && LC_ALL=C grep -H '^DIRECT_CROSSINGS ' *.log) >"$work/archive.txt"
diff docs/qualification/dec26/trace-encoded/archive.txt "$work/archive.txt"
cut -d' ' -f3- "$work/archive.txt" | jq -s '[length, (map(select(.fails_latency))|length), (map(select(.fails_before_publication))|length)]'
```

## Implementation tested

The [experimental service](early.patch.gz) stages the canonical
eight words in the IPC buffer immediately after checking the request
and owner. This gives the compiler a STATUS-specific call site for
the existing serializer. The bound IRQ still uses Recv with no pending
reply. No reservation or authority changes. Linked text increased
from [31,406 bytes](stock.size) to [31,904 bytes](early.size).
Inspect [stock](stock.asm.gz) and [experimental](early.asm.gz) code
with `llvm-objdump -d --no-show-raw-insn` on serial_pd.elf.

The retained [host check](host-base.log.gz) exercises each of eight
callers at each of eight slots, open and closed, with distinct counts,
sticky error flags and poisoned reply storage. The [additional
assertions](equiv.patch.gz) checked the [experimental encoder](host-trial.log.gz)
against the same eight-word oracle. These are component checks.

## Six paired Arm boots

Each cell gives median throughput loss and p99 latency increase, both
as percentages. Each pair must be strictly below 5 and 10. The final
column is the maximum direct-to-drain interval in guest ticks at
62.5 MHz. All 600 generations met the one-second deadline and passed
the ordered decision, loss, recovery and authority checks.

| Run | Direct | Batch | Combined | Drain ticks |
| --- | ---: | ---: | ---: | ---: |
| stock-1 | −24.50 / 17.30 | 2.95 / 25.49 | 2.19 / 25.16 | 28482670 |
| early-1 | 10.98 / −3.40 | 47.27 / −17.55 | 47.03 / −17.54 | 24740124 |
| early-2 | −10.42 / −92.37 | 49.31 / 50.31 | 48.87 / 50.19 | 37640024 |
| stock-2 | 2.99 / 390.71 | 11.24 / −3.77 | 12.09 / −0.89 | 18742142 |
| stock-3 | 4.45 / −55.94 | 11.61 / 31.00 | 9.70 / 30.97 | 18983065 |
| early-3 | 22.21 / −0.51 | 2.18 / 1.31 | 3.12 / 1.49 | 24965734 |

Keep the production service unchanged. All three candidates missed
at least one cost. The controls also missed. The 30-boot campaign is
still required for a qualifying implementation. No speedup follows
from this comparison.

### Reproduction

Use the [lab setup](../../runbook.md) and one private build directory
on Linux x86-64 with Clang 23, the four-board release Microkit
2.3.1-agentos-e60776ac-cr2 SDK and QEMU 10.2.1 TCG Arm virt, one
Cortex-A57. Set PROOF to this directory. Use the table order above.
Apply both patches for early and reverse both for stock. For each
run preserve the combined log, return status and image SHA-256 before
building the next image. Keep the same CPU masks on the i9-14900KF.
Some offline Rust work overlapped boots on other logical CPUs.

    make test-log-ring-host
    gzip -dc "$PROOF/early.patch.gz" "$PROOF/equiv.patch.gz" | git apply
    make test-log-ring-host
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    gzip -dc "$PROOF/early.patch.gz" "$PROOF/equiv.patch.gz" | git apply -R

Use test-serial-rx-pressure instead of test-trace-paired for the final
candidate-only UART check. The extra host assertions only affect
test-log-ring-host. Keep RX data out of the timing comparison.

[make qualification-trace-encoded-replay](encoded.log.gz) confirmed
the two direct p99 misses on stock. In stock-1 four generations had
already crossed by return. In stock-2 generations 1 and 48 had already
crossed and 44 first crossed afterwards. All three experimental boots
met direct p99, with no individual crossings, but two missed direct
median and two missed batch costs.

The [RX run](paired/rx.log.gz) checked 41,608 bytes, 1,300 malformed
request denials and four TX checkpoints. Replacing all three rx.*
files in a copy of paired/ with the matching names from the
[short collector run](../trace-quick/paired/) caused the expected
[identity rejection](swap.log.gz) with SCHED_WORK pointing to the
parent of that copy. From the retained checkout also run
`cargo test --locked --offline -p xtask --lib direct_crossings`
and [make test-host](host.log.gz).
