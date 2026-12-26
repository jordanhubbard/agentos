# Longer scheduling periods at both serial endpoints

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base source IDs](base.gz) ·
[Reproduction checks](../../../../xtask/src/qualification/trace_periods.rs)

Earlier [wait measurements](../trace-preempt/README.md) found requester
replenishment during all 19 direct calls lasting at least 25 ms.
[Extending only the requester](../trace-syscalls/README.md#longer-requester-reservation)
left batch cost outside the limits. Give both endpoints the same longer
burst budget and period at 4% each. The collector keeps 2 ms per 50 ms.
Retain the original status protocol, refills, priorities, private pool
pressure, timing points, notification, denial, loss and recovery checks.

## New diagnostic in paired series

[Series replay](../../../../xtask/src/qualification/trace_series.rs)
now emits long-pairs.json for paired pressure. Each boot includes its
log digest. For each scope and order, count generations with neither,
only plain, only traced or both durations at least 1,562,500 ticks
(25 ms on this board). The first generation is traced first.
A missing timing sequence has null pairs. This fixed reference
allows cross-period comparison. It neither changes the gate nor
identifies which thread was waiting.

|Profile and scope|Neither|Plain only|Traced only|Both|
|---|---:|---:|---:|---:|
|Original 50 ms direct|2562|64|74|0|
|Original 50 ms batch|0|33|55|2612|
|100 ms direct|293|4|3|0|
|100 ms batch|61|83|111|45|
|200 ms direct|296|2|2|0|
|200 ms batch|155|73|66|6|

The [original](long-pairs.json) is a [failed offline replay](replay.log.gz)
of the [prior cutoff series](../trace-cutoff/README.md), with complete
samples on 27 boots. Boots 27–29 timed out and have no distribution.
All 138 long direct pairs in the complete boots had only one long
side. At 100 ms, 194 of 300 batch pairs had exactly one long side
versus 88 of 2700 in the earlier series. This complicates median and
tail comparisons. The [pilots](pairs.jsonl) and earlier campaign ran
at different times and host loads. No pooling for acceptance.

## Paired pilots

[Timing rows](data.jsonl) report each scope separately. Signed median
rate loss / p99 increase in percent must be below 5 / 10 per boot.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|100-1|4.76 / −76.35|42.01 / 29.02|41.59 / 10.42|
|200-1|0.05 / 77.05|−13.01 / −3.16|−17.72 / −3.16|
|200-2|12.58 / 905.33|23.30 / 0.49|28.65 / 0.49|
|100-2|5.75 / 44.39|13.54 / 3.51|18.04 / 3.58|
|100-3|7.32 / 5454.21|19.78 / 0.87|29.00 / 0.88|
|200-3|13.45 / −93.98|11.80 / 4.46|13.02 / 2.22|

All six passed protocol and deadline checks. In 200-2 the plain batch
median was 238797.5 ticks and the traced median was 311331 ticks.
Their p99 values were 11888810 and 11947328 ticks. A small relative
tail difference can accompany long absolute delays. Neither profile
meets the criteria to advance to a 30-boot run. Retain the originals.

## Reproduce

Use the [paired lab](../trace-paired/README.md#procedures) at
f028d308 with the pinned SDK and QEMU 10.2.1. Set PROOF to this
directory and use a private checkout with trace overrides cleared.

```bash
set -eu
for id in 100-1 200-1 200-2 100-2 100-3 200-3; do
    patch="$PROOF/${id%-*}.patch"
    git apply "$patch"
    rc=0
    timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
    echo "$rc" >"$id.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
    git apply -R "$patch"
    test "$rc" = 0
done
```

On the evidence revision replay the prior failures with

```bash
archive=docs/qualification/dec24/trace-cutoff/bound/series
dir=$(mktemp -d)
for i in $(seq 1 30); do
    gzip -cd "$archive/$i.log.gz" >"$dir/$i.log"
    cp "$archive/$i.rc" "$dir/"
done
AOS_TRACE_REPLAY="$dir" make qualification-trace-paired
```

Expect an incomplete functional series and compare the new
long-pairs.json to the retained file. Run
`cargo test --locked --offline -p xtask longer_paired_reservations`
to recompute all six lab profiles and reject crossed bindings.

[make test-host](host.log.gz) passed. [The xtask suite](xtask.log.gz)
passed 517 tests with ten ignored on the [host sources](host.gz).
