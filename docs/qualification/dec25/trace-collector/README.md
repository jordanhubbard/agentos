# Serial trace costs after collector framing

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Recovery regression](../../dec24/trace-recovery/README.md)

## Verdict

**Cost gate failed.** All 30 sequential boots completed 100 paired
generations each (390,000 timed serial calls total). They shared
[one loader and board image](series/images.json), and met
[scheduling](series/timings.json), [authority and pressure](series/authority.json)
and [launcher consistency](series/summaries.json) checks. The maximum
time from the traced direct call to observed consumption was 757.989 ms.
Only boots 2, 4, 10, 16, 18, 20, 25 and 27 passed all six cost checks.
Both [live](campaign.log) and [offline](offline.log) Make commands
returned 2. The [offline report](offline.json) matched every timing
field except the replay flag. The image, authority, summary, long-pair
and direct IPC reports matched byte for byte.

Percentages below are medians of per-boot changes. A boot must meet
both strict limits in each scope. Medians cannot qualify the campaign.

|Scope|Median rate loss|Median p99 increase|Rate misses|p99 misses|Pass both|
|---|---:|---:|---:|---:|---:|
|Direct|3.49%|0.14%|7|9|15/30|
|Batch|1.25%|2.32%|3|11|17/30|
|Combined|1.29%|2.48%|5|12|16/30|

With the same control samples, [crossings](tails.json) occurred in
both orders. The direct, batch and combined counts were 10, 20 and 21
when traced first and 16, 19 and 22 when traced second. No generation
crossed in more than three boots for direct or two for either other
scope. At least 13, 20 and 23 traced observations respectively would
need improvement to clear p99. These counts do not establish causality.

The [IPC bounds](series/ipc.json) rule out removing just the work after
direct IPC return as a sufficient fix in boots 1, 3, 8, 9, 11, 14, 23 and
29. Even the lower bound on traced IPC p99 reached the limit versus
the full plain p99. In the remaining direct p99 miss, [boot 13](series/13.log.gz),
generation 44 spent 3,365 ticks through IPC and another 2,803,608
ticks through validation and publication. That interval can include
descheduling. Do not infer a 45 ms memory copy. Keep #492 open.

## Setup

The ordinary campaign uses ec6c3dd2 with the updated collector and
the unchanged paired workload. The [source manifest](source.gz)
records Git object IDs from the actual build directory. This private
copy has older Git metadata. Use the manifest and per-boot launcher
hashes to identify inputs. The SDK directory named sdk-v080 reports
Microkit 2.3.1-agentos-e60776ac-cr2. QEMU 10.2.1 TCG runs one Cortex-A57
on Arm virt. A single 2 ms per 50 ms reservation applies separately to
the requester, serial driver and collector. This is a guest elapsed-time
test at 62.5 MHz. It includes time off CPU. CPU masks on the shared
i9-14900KF host do not guarantee exclusive execution. The lab and
host tests below overlapped part of the ordinary campaign.

The [series reader](../../../../xtask/src/qualification/trace_series.rs)
now reports which traced generations reach or exceed 110% of their
boot's plain p99. Given plain p99 B, the largest permitted integer
tick count is floor((11B − 1) / 10). Combined ticks are summed within
a generation before ranking. With 100 pairs the second largest
observation determines p99, so at most one crossing is allowed.
For fixed control observations, k crossings require changes to at
least max(0, k − 1) traced observations. Odd generations run the traced
member first. The output is descriptive. It imposes no new timing
limit and does not excuse a miss.

[Historical replay](historical.log) reproduced the [earlier timing
report](../../dec24/trace-snapshot/framing/series/replay.json) byte
for byte. All 30 earlier logs lack the [current image receipts](historical-images.json)
and fail the current gate. The [historical counts](historical.json)
give 12 direct, ten batch and ten combined p99 misses. At least 37,
20 and 20 observations respectively would have to change. Some
observations contribute to multiple scopes.

## Six separate instrumented boots

The [private patch](joint.patch) stores four additional u32 values
per generation after the corresponding final timestamp. It adds no
counter reads. It reports both direct IPC intervals, the traced batch
through append and the elapsed signal interval after all timed work.
The remaining traced batch time is the residual from signal return
through observing consumption, including any yields. The additional
stores and image layout can affect scheduling.

The [reader](../../../../xtask/src/qualification/trace_joint.rs)
checks ordered rows, pressure, authority, scheduling, launcher
summaries and direct rank agreement. It rejects impossible component
durations. Ordinary qualification rejects these captures even when
the lab banner is removed. All six used the same image and completed
the protocol. Across 600 traced batches, elapsed ticks through append
accounted for 93.25%, the signal interval 2.11% and the remaining
wait 4.64%. The first interval includes 64 real status calls.

[Results](lab/results.jsonl) compare each observed test to an
optimistic calculation. Keep the entire untraced side unchanged.
On the traced side retain only direct IPC and batch time through
append. This removes direct validation and publication, the signal
and remaining wait. Sum by generation and rank again. It retains
batch decision encoding and the append. No inference about a changed
schedule is justified. Each cell gives median rate loss / p99 increase
as percentages, with strict limits of 5 / 10.

|Boot|Observed direct|Observed batch|Observed combined|Reduced direct|Reduced batch|Reduced combined|
|---|---:|---:|---:|---:|---:|---:|
|1|4.22 / 19.04|-2.32 / 0.56|-2.44 / -0.14|-1.28 / -92.23|-4.03 / 0.45|-4.29 / -0.25|
|2|8.31 / 82.67|3.65 / 29.23|3.56 / 29.2|3.5 / 82.26|2.57 / 1.29|2.56 / 1.24|
|3|-2.47 / -68.75|7.18 / -0.27|7.52 / -25.33|-9.05 / -68.79|5.63 / -0.67|5.69 / -25.92|
|4|20.47 / 5841.61|2.07 / 0.92|2.04 / 0.94|12.84 / 28.34|1.22 / -0.08|1.18 / -0.1|
|5|2.81 / 244.8|2.52 / 10.63|2.44 / 10.6|-2.93 / 79.2|1.99 / -0.9|1.95 / -0.98|
|6|0.04 / 31.51|-0.18 / 95.81|-0.35 / 95.94|-5.46 / 31.03|-0.7 / 47.01|-0.93 / 47.15|

No diagnostic boot met every observed limit. Only boot 1 cleared
every reduced comparison. Direct p99 still missed on boots 2, 4,
5 and 6. Boot 3 still missed batch and combined median rate. Boot
6 still missed both corresponding p99 limits. With these timings
held fixed, reducing the direct copy and wakeup alone is insufficient.

## Reproduction

The [expanded manifest](worktree.gz) compares paths tracked at
ec6c3dd2 outside docs, skills, litai, .github and .git. Of 2,230 blobs
in this comparison only DESIGN.md differed. SDK files and untracked
inputs are outside that comparison. The [host manifest](host.gz)
covers the later reader changes. Follow the [paired setup](../../dec24/trace-paired/README.md#procedures)
and set SEL4_SDK to the matching installed SDK. Use a disposable
worktree at ec6c3dd2 for the live run and a different copy at that
revision for the instrumented run. Set PROOF to this directory on
the reader revision and TMPDIR to /var/tmp.

```sh
timeout -k 30 4800 taskset -c 20-23 make qualification-trace-paired
```

In the separate lab copy run

```sh
git apply "$PROOF/joint.patch"
for i in 1 2 3 4 5 6
do
    timeout -k 15 650 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"joint-$i.log" 2>&1
done
```

On the reader revision run

```sh
cargo test --locked --offline -p xtask --lib trace_series::joint -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
work=$(mktemp -d)
for i in $(seq 1 30)
do
    gzip -dc "$PROOF/series/$i.log.gz" >"$work/$i.log"
    cp "$PROOF/series/$i.rc" "$work/"
done
AOS_TRACE_REPLAY="$work" make qualification-trace-paired
```

The [host suite](host.log.gz) passed. The [xtask suite](xtask.log.gz)
passed 532 tests with ten ignored. The four joint tests include
synthetic comparisons on the strict cutoff, plus mutations of a real
capture. For [adversarial replay](reject.json) use an empty directory
with five copies of ordinary boot 1 and zero statuses. Leave 1 and 2
unchanged, delete the first peer-ticks row in 3, insert
`trace-intervals 1 1 1 1 1` after the first batch-ticks row in 4,
and renumber the second peer-ticks row to generation 1 in 5. Leave
the other slots absent. The reader accepted only the original and
issued no crossing estimates for invalid slots. The missing slots
are not additional test launches.
