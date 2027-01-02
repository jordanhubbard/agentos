# A short collector period at fixed requester and serial periods

[Acceptance](criteria.txt) · [Previous schedule](../trace-frame-five/) ·
[Full private patch](trial.patch.gz) · [Patch comparison](delta.txt.gz) ·
[Reader](../../../../xtask/src/qualification/trace_trio.rs) · [Toolchain](versions)

The previous experiment shortened the requester and serial service
periods together. All three direct p99 checks passed, while all three
batch and combined median costs missed. A collector that exhausts its
budget can wait longer than either peer. This trial tests whether
shortening that window improves the end-to-end result.

Both profiles keep the full register STATUS path, grouped collector
writes and active scheduling with priorities 150/225/235, 56 extra
refills and zero flags. Requester and serial each receive 200 µs per
5 ms. The control (five) gives the collector 2000 µs per 50 ms. The
candidate (trio) gives it 200 µs per 5 ms. The average reservation
remains 4% per role. This changes burst and period together. A shorter
period also increases the opportunities for budget exhaustion.

## Reproduction

Use the same [source revision](base) in an isolated disposable clone
with the two checked-out vendor repositories and pinned Cargo.lock.
Keep the reporting checkout separate. Set TRACE_FRAME_LAB to the
clone's absolute path and MICROKIT_SDK to the four-board SDK. The
lab target locks that clone and reverses each patch after testing.
Build paths can affect DWARF and packed image hashes. Compare fresh
identities separately. Keep archived pins unchanged.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK TRIO_SCREEN
    make GUEST_OS=none qualification-trace-trio-replay
    make GUEST_OS=none qualification-trace-trio-screen

For a fresh series on a host with the recorded CPU topology use

    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-trio-live \
        TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/live"

Each timed boot alternates the traced arm over 100 generations under
pool exhaustion. Each arm runs one direct call and a 64-call batch.
Only the plain arm of the same boot determines acceptance. Direct,
batch and combined each require median throughput loss below 5% and
p99 latency growth below 10%. Combined ranks sum within generation.
The deadline runs from traced direct start until drain, including the
intervening plain direct call on odd generations and the plain batch
on even ones. Guest ticks at 62.5 MHz include scheduling and host
delay. These elapsed measurements cannot identify collector CPU time
or count replenishments. This is Arm virt TCG on a shared Linux host.

## Timed results

Cells give median throughput loss / p99 growth as percentages. Lower
is better and negative values favor tracing. The decision uses unrounded
integer ranks. The last column gives peak direct-to-drain elapsed time.

| Boot | Direct | Batch | Combined | Peak ms |
|---|---:|---:|---:|---:|
| trio-1 | 5.06 / 66.04 | 14.30 / −14.47 | 19.61 / −14.46 | 700.92 |
| five-1 | −0.71 / −0.65 | 15.72 / −3.35 | 21.66 / −3.25 | 804.47 |
| five-2 | 4.95 / 38.72 | 10.90 / 22.56 | 11.21 / 23.62 | 726.20 |
| trio-2 | −1.15 / 92.55 | 6.70 / −15.91 | 3.95 / −10.82 | 823.94 |
| trio-3 | −1.38 / −1.86 | 11.06 / −26.79 | 6.45 / −26.79 | 631.37 |
| five-3 | 0.43 / −31.55 | 21.47 / −7.31 | 12.51 / −8.29 | 950.45 |

The collector change failed the batch median criterion on every boot.
The control also failed that criterion three times. A better batch
p99 in all three candidate runs did not compensate for those misses.
Two candidates missed direct p99. The third missed the combined median.
The control also failed to repeat the previous three direct p99 passes.
Six samples of boot-level variation cannot isolate causality.

Among 150 candidate intervals of each parity, 2 odd and 16 even took
at least half a second. Even intervals include a complete plain batch.
No arm or long interval was dropped. Keep stock and the prior
[thirty-boot failure](../../dec29/trace-bounded/). No qualification,
physical timing or production kernel change follows.

## Checks

[Live](live.gz) completed the [eight launches](order) with zero return
codes. The six timed builds shared requester, service and collector ELF
digests. The RX build passed receive pressure. The last boot passed the
stock protocol after patch reversal and the [lab was clean](restored).
[Replay](replay.gz) validated order, exact build pins, schedules, pressure,
authority, decision records, recovery, drain and stock restoration.
The [cost rows](costs.jsonl) retain the misses. The [screen](screen.gz)
returned Make status 2 as expected with zero full passes in either set.
[Duplicate rejection](duplicate.gz) replaced trio-2.log.gz with trio-1.log.gz
in a private scratch copy and replay refused the repeated timing series.
The [guard tests](guards.gz) check the half-second counter, schedule
mutations and private image exclusion with substituted stock markers.
[Prior replays](prior.gz) cover frame-five and fold.

    make GUEST_OS=none qualification-trace-frame-five-replay qualification-trace-fold-replay
    cargo test --locked --offline -p xtask --lib -- collector_schedule_is_bound retain_intervening_work exchanged_endpoint_periods_cannot_claim_stock private_period_image_cannot_claim_stock_schedule
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The [first host run](host.gz) failed the Rust format check on module
ordering. Rustfmt moved the declaration after phases.
The [rerun](final.gz) passed including 729 library tests with 204 ignored.
