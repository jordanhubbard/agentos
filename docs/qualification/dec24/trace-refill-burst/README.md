# Longer requester periods without extra refills

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Source IDs](base.gz)

The [budget probe](../trace-budget/README.md) measured fewer retries
with zero extra requester refills. The [earlier longer period](../trace-syscalls/README.md#longer-requester-reservation)
kept all extra refills. Test the combination with no probe. Keep
the default minimum on the requester. The service
and collector keep 2 ms every 50 ms and 56 extra refills. All three
keep a 4% nominal share. Larger requester budgets can both permit
longer bursts and increase waits after exhaustion.

The private root checks each scheduling binding and emits the changed
receipt after a successful setup. The private launcher requires the
same receipt. The [replay](../../../../xtask/src/qualification/trace_periods.rs)
checks rejection by the ordinary schedule verifier, one image per
group, distinct timings, verified pool pressure, authority and ordered
decisions, and compares guest rows to the recorded results.

## Pilot measurements

Each cell gives median rate loss / p99 latency increase in percent.
See [guest costs](data.jsonl) for the unrounded values.

|Period and log|Direct|Batch|Combined|
|---|---:|---:|---:|
|[100-1](100-1.log.gz)|10.58 / 51004.53|52.59 / -1.07|52.58 / -0.20|
|[200-1](200-1.log.gz)|9.74 / 52255.22|-670.54 / 2.05|-5.52 / 2.05|
|[200-2](200-2.log.gz)|10.06 / 1.45|8.31 / 4.34|7.79 / 4.32|
|[100-2](100-2.log.gz)|12.28 / 47.90|90.60 / -1.05|93.59 / -1.05|
|[100-3](100-3.log.gz)|3.00 / 17458.86|50.68 / 69.72|50.60 / 69.69|
|[200-3](200-3.log.gz)|6.85 / 9.95|25.45 / 1.00|25.25 / 1.00|

All six completed the workload, recovery and one-second checks.
None met the direct cost limits. Both batch and combined cost passed
only on 200-1. The large p99 changes on 100-1 and 200-1 are ratios
of millisecond waits to submillisecond baselines. Negative rate loss
uses the same formula as every other launch (one minus plain over
traced median duration). It can have magnitude over 100%.

## Where the waits occurred

A long observation lasts at least 25 ms. That fixed diagnostic
cutoff is independent of the chosen period. Each row summarizes
300 chronological pairs. Traced runs first on odd generations and
plain runs first on even ones. For example, second-only sums the
traced-only bin in plain-first pairs and the plain-only bin in
traced-first pairs. [New pairs](pairs.jsonl) and [previous pairs](previous.jsonl)
are replayed from guest timing rows. The previous runs are the
[three uninstrumented pilots](../trace-budget/README.md#pilots-without-markers-or-plugin)
on a separate revision and host load. No pooling for qualification.

|Requester ms|Scope|First only|Second only|Both|Neither|
|---|---|---:|---:|---:|---:|
|2/50|Direct|1|4|0|295|
|4/100|Direct|0|4|1|295|
|8/200|Direct|4|3|0|293|
|2/50|Batch|121|111|51|17|
|4/100|Batch|68|128|65|39|
|8/200|Batch|75|162|36|27|

The longer reservations did not reduce the number of direct pairs
with a long wait. Both had more second-only than first-only long
batches. Alternation balances which mode runs second across the whole
boot, but does not guarantee similar exposure to replenishment.
Keep the normal reservations and the existing qualification gate.

## Reproduction

Use the [paired setup](../trace-paired/README.md#procedures) in
a private tree of fdf808a8 with Linux, SDK 0.8.0 release and QEMU
10.2.1 TCG, Arm virt, one Cortex-A57. Set PROOF to this evidence
directory on the later revision. Both [100 ms](100.patch) and
[200 ms](200.patch) patches apply to the same original tree.

```sh
set -eu
for id in 100-1 200-1 200-2 100-2 100-3 200-3
do
    period=${id%-*}
    git apply "$PROOF/$period.patch"
    rc=0
    timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
    echo "$rc" >"$id.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
    git apply -R "$PROOF/$period.patch"
done
```

On the evidence revision run
`cargo test --locked --offline -p xtask --lib trace_series::calls::periods`
to [replay](replay.log) these measurements and earlier profiles.

[make test-host](host.log.gz) passed. [The xtask suite](xtask.log.gz) passed 526 tests with ten ignored on the [host sources](host.gz).
