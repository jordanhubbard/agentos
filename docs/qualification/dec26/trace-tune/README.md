# Cortex-A57 compiler pilot and recurring p99 generations

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Measurements](paired/) · [Replay](tune-replay.log.gz)

All six launches completed the protocol. None met all six cost limits.
Keep production flags unchanged. The candidate missed the direct median
rate limit in every trial. Per the criteria this ended the experiment
before the 30-boot promotion run.

Each cell gives median rate loss / p99 latency increase in percent.
Negative values are improvements. Limits are strictly below 5 / 10.

| Boot order | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | -32.10 / 331.06 | 9.72 / 48.73 | 9.60 / 48.65 |
| tune-1 | 18.35 / 13.48 | 3.91 / 23.13 | 3.62 / 24.41 |
| tune-2 | 8.29 / 1.63 | -0.42 / 22.61 | -0.93 / 22.81 |
| stock-2 | 2.84 / 2479.50 | -0.41 / 1.63 | 1.06 / 13.14 |
| stock-3 | 1.06 / 988.16 | 65.70 / 1.68 | 65.56 / 64.14 |
| tune-3 | 7.94 / -97.48 | 43.88 / 29.10 | 3.08 / 1.46 |

## Reproduction

Two local build copies, one stock and one with [this patch](tune.patch)
applied with `git apply` before building. Use the Arm release MCS SDK
2.3.1-agentos-e60776ac-cr2-four-board, Clang 23.0.0git and QEMU 10.2.1
TCG, Arm virt, one Cortex-A57, 2 GiB. In each copy as ordered above run

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

The first tuned build has three matching compile lines. Disassembly
instruction counts for requester, driver and drain changed from
8229/7576/7280 to 10136/7973/7446. Image hashes stayed fixed within
each variant and differed between variants. Host builds overlapped
parts of this work. These emulator samples cannot attribute variance to
a specific instruction or establish hardware cost.

    make qualification-trace-tune-replay
    make qualification-trace-reset-replay qualification-trace-release-replay
    make qualification-trace-service-period-replay qualification-trace-admission-replay qualification-trace-residency-replay

Each replay passed one archive test. This checks evidence integrity,
independently of the cost verdict. On a temporary copy of the reset
archive, inserting a second baseline_p99 field with value zero immediately
before the real field in the stock-1 peer summary [passed before](dup-before.log.gz)
and [failed after](duplicate-after.log.gz). Pilot replay now checks the
canonical summary lines against guest data, including count and order.
A separate change to the child IRQ authority [also failed](invalid-after.log.gz).

## Do the same generations set p99?

Each TAILS line and each paired series recurrence.json reports the
second largest of 100 samples and every generation at or above it.
Combined samples add the two timings for the same generation in 64 bits
before ranking. Counts are by boot, with no weighting by latency.
No generation appeared in a given tail on all three boots of either
variant. This small sample does not rule out periodic interference.

To reproduce the independent archive checks, repeat for trace-refill-balance
and trace-status-reply. Both commands to qualify are expected to fail.

    source_dir=docs/qualification/dec25/trace-refill-balance/series
    capture=$(mktemp -d)
    for n in {1..30}; do
        gzip -dc "$source_dir/$n.log.gz" >"$capture/$n.log"
        cp "$source_dir/$n.rc" "$capture/"
    done
    AOS_TRACE_REPLAY="$capture" make qualification-trace-paired

[Refill balance](recurrence.json.gz) supplied all 30 boots and
[failed cost](series.log.gz). Generation 1 occurred most often in direct
tails, 5/30 plain and 4/30 traced. The most frequent traced combined
generations were 1 and 63 at 4/30 each. Dropping startup would still
leave late outliers. [Status reply](incomplete.json.gz) retained boot 2
with null tails, counted 29 boots and [failed functionality](series2.log.gz).

[Host tests](host.log.gz) passed with optional RemoteOS SDL unavailable.
The [initial xtask run](unit.log.gz) failed 17 tests in a disposable
copy without Git metadata. With repository metadata restored the
[rerun](unit2.log.gz) passed 595 tests, 21 ignored, using
`cargo test --offline --locked -p xtask`.

[OS regression](gate.log.gz) in a separate local build copy with the
updated trace tools passed 27 Arm, 10 x86-64 and 10 RISC-V QEMU
checks including two-guest VNET. Command was
`timeout -k 15 1800 taskset -c 12-19 make gate QEMU_TEST_TIMEOUT=300`.
This regression uses stock compiler flags and does not certify M3 cost.
The default replay target was also run in the shared checkout and
produced identical PILOT and TAILS lines.
