# Arm serial delivery deadlines and replenishment intervals

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Pilot criteria](criteria.txt) · [Replay criteria](replay-criteria.txt)

## Reconstructing observed drain latency

`make qualification-trace-paired` now writes delivery.json. The ordinary
100-generation workload uses the same 62.5 MHz guest counter for both
modes. Its combined cost sums the traced direct request and traced batch.
The one-second deadline also includes a plain request on odd generations,
a plain batch on even generations, and transitions between intervals.
The deadline ends when the requester observes the consumer tail. This
cannot determine when the bytes reached a downstream console.

For each completed boot the [reader](../../../../xtask/src/qualification/trace_delivery.rs)
identifies the two longest drain intervals (earlier generation first for
ties), the interposed segment and the remaining ticks to the exclusive
deadline. Transition time is the residual after subtracting the three
measured intervals. It includes bookkeeping and any intervening waits.
Residuals of at least 25 ms appear separately in generation order. This
threshold matches long-pairs.json and has no effect on acceptance.
Unusable boots have null ticks. See cutoffs.json for attributed timeouts.
A report describes the measurements even if a later image or authority
check fails. Always consult the whole gate.

The [previous campaign](../trace-status-reply/series) reproduced its
failure. Boot 2 missed the deadline. Of 2,900 completed intervals,
[13 had long transitions](prior.json.gz), eight with an intervening
plain request and five with a plain batch. The largest transition was
3,158,332 ticks (50.53 ms). The longest successful drain was generation
30 of boot 3 (40,791,348 ticks, 652.66 ms). The plain batch consumed
18,771,995 ticks, the traced request 18,920 and the traced batch and
drain 22,000,041. Only 392 ticks remained unattributed. This evidence
cannot identify the thread or cause of a scheduling delay.

Reproduce from the repository root using an absolute scratch path.

    p=docs/qualification/dec25/trace-status-reply/series
    export AOS_TRACE_REPLAY=$(mktemp -d)
    for n in $(seq 1 30); do
      gzip -dc "$p/$n.log.gz" >"$AOS_TRACE_REPLAY/$n.log"
      cp "$p/$n.rc" "$AOS_TRACE_REPLAY/"
    done
    make qualification-trace-paired
    sed -i '0,/^peer-drain 2 /s//peer-drain\npeer-drain 2 /' "$AOS_TRACE_REPLAY/1.log"
    make qualification-trace-paired

Both commands should fail. The unmodified replay matched timings.json
apart from the replay flag. Authority, images, summaries, IPC, tails,
savings and long-pairs outputs matched byte for byte. On the damaged
stream [2952ce12](old-verdict.json) accepted boot 1 despite the extra
truncated record. The [current reader](truncated-verdict.json) rejects
it and leaves [its delivery result](truncated.json.gz) null. Compare
the digest in that file against old-verdict.json.

## Scheduling trials

From 2952ce12 on a disposable configured tree apply exactly one of
base.patch.gz, half.patch.gz or quarter.patch.gz from this directory.
Use D for the absolute evidence path and group for the patch stem.

    gzip -dc "$D/$group.patch.gz" | patch -p1
    for n in 1 2 3; do
      timeout -k 15 540 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    done

Each private image uses the [IRQ binding](../trace-irq-refills/README.md)
and a sporadic requester with maximum extra refills. Serial stays at
2 ms per 50 ms. The base, half and quarter requester and collector
reservations are 2 ms per 50 ms, 1 ms per 25 ms and 500 µs per 12.5 ms
respectively. The nominal CPU shares stay at 4%. The private root and
launcher agree on an explicit post-bind receipt. The ordinary reader
excludes all lab captures. One AArch64 virt TCG vCPU ran per emulator
using the [same toolchain](../trace-early/tools.txt). Host contention
and scheduling may affect the results.

For the [matched trials](matched.txt), all25 and all12 use the same
25 ms and 12.5 ms periods on serial as on the other two contexts.
Use CPUs 24-27 for all12 and 20-23 for all25. Before all25 the scratch
tree had the new series reader and an older launcher without drain_ticks.
All three initial commands failed compilation (build-failed logs).
The input hashes were checked against the baseline after restoring
the matched launcher and reader, before applying all25.patch.gz again.

Each cell gives median rate loss / p99 latency increase as percentages.
Require strictly below 5 / 10 in all three columns in every boot.
Negative values indicate faster recorded traced times.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|base 1|4.05 / 1392.03|0.55 / 0.69|0.78 / 0.63|
|base 2|4.05 / -97.67|-91.23 / 50.25|-87.58 / 50.52|
|base 3|4.54 / 46948.93|0.94 / -31.18|0.97 / -1.10|
|half 1|4.32 / 0.04|0.65 / -14.12|0.72 / -14.14|
|half 2|3.78 / 0.16|0.86 / 40.54|0.81 / 40.56|
|half 3|5.51 / -0.01|6.02 / 7.49|1.04 / 1.30|
|quarter 1|2.92 / -0.03|0.70 / 49.93|0.67 / 33.83|
|quarter 2|4.06 / 1.81|0.77 / 62.20|0.76 / 44.78|
|quarter 3|2.45 / 0.39|0.75 / 12.83|0.69 / 12.79|
|all25 1|5.66 / 0.09|0.66 / 20.50|0.67 / 20.49|
|all25 2|0.43 / 0.21|4.67 / -3.12|1.10 / -2.32|
|all25 3|-4.78 / 0.27|0.75 / 3.50|0.75 / -1.08|
|all12 1|5.91 / 0.82|0.62 / 25.15|0.66 / 25.10|
|all12 2|2.83 / -12.83|0.40 / -17.53|-1.32 / -17.54|
|all12 3|21.79 / 0.05|8.62 / 12.56|0.58 / 0.96|

All 15 experimental boots passed the functional protocol. Four met
all costs. The three quarter trials measured traced direct p99 between
12.15 and 12.35 ms but missed batch latency by the ratio test every
time. Matching the serial reservation at 12.5 ms still gave two batch
latency misses. The best count was two of three at all25. The maximum
drain across the 15 boots was 18,739,619 ticks (299.83 ms), and one
transition reached 25 ms. The [replay](delivery.jsonl) includes the
individual p99s and worst intervals. **Keep the ordinary schedule.**
No group met the three-pilot criterion for a new 30-boot campaign.

On the reader revision run

    cargo test --locked --offline -p xtask --lib trace_series::delivery -- --nocapture
    make test-trace-paired QEMU_TEST_TIMEOUT=300
    cargo test --locked --offline -p xtask
    make test-host

The two [replay tests](replay.log.gz) check arithmetic, ties, strict
deadline and malformed inputs, five distinct image pairs, distinct
observations, binding markers, status verification, authority, pressure,
launcher summaries and exclusion of lab boots from ordinary qualification.
The separate [ordinary image](verified.log.gz) passed protocol but missed
batch rate (19.16% loss). This change affects host evidence collection.
It makes no new OS, physical or release claim.

The [host suite](host.log.gz) and [Rust tests](unit.log.gz) passed
with 557 Rust tests enabled and 15 ignored. Formatting also passed.
