# Separate collector and IPC refill limits

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch plan](order.txt) · [Actual starts](launches)
· [Base and tools](versions) · [Board logs and receipts](paired/)

## Experiment

A [previous trial](../trace-dual-eight/) reduced the extra refill
records for the requester and serial PD together. Here the collector
also varies independently. Refills describe when charged time can
be spent again. All four builds preserve the 2 ms per 50 ms grant for
each of these three scheduling contexts, their sizes, flags, priorities
150/225/235, the kernel, transport and wire format.

| Image | Requester | Serial | Collector |
|---|---:|---:|---:|
| stock | 56 | 56 | 56 |
| sink8 | 56 | 56 | 8 |
| dual8 | 8 | 8 | 56 |
| all8 | 8 | 8 | 8 |

Counts are extra records. The disposable patches change the requested
counts, the bindings checked before root emits its receipt, and the
matching launcher expectation. An eight-record receipt cannot pass
the stock gate. Both plain and traced arms run the same 100 generations,
one STATUS request and a batch of 64 per arm. One notification covers
the two separately published records. The drain deadline starts with
the direct call and includes intervening plain work. Guest ticks at
62.5 MHz include descheduling. Shared host load can affect these
measurements. The first and second ranking test builds overlapped
some launches on other host CPUs.

## How many generations need to change?

The pilot reader prints MINIMUM_GENERATIONS. The ordinary paired series
writes minimum-generations.json keyed by boot and log digest. Each field
answers an independent question about the original ranks. Zero means
both limits already pass, a positive count is the fewest traced samples
that must change, and null means even changing every allowed sample
cannot suffice. Missing IPC evidence leaves the whole estimate null.

- direct_to_ipc allows removal of everything after the measured direct
  IPC return while holding each IPC interval fixed.
- batch_up_to_50ms allows at most 3125000 ticks of reduction for each
  selected batch, with a minimum remaining time of one tick.
- combined_batch_up_to_50ms applies that same hypothetical reduction to
  the batch term of each same-generation sum. Its direct term is fixed.

No field identifies a cause or predicts a new schedule. The three
optima may select different generations. Never add them. The ordinary
verdict still uses every measured duration.

For the 100-sample comparison, use the strict integer thresholds for
the sum of ranks 50 and 51 and for rank 99. Improving a selected
observation as far as allowed can only help, so rank 50 must be one
of the original or reduced durations in an optimum. For each feasible
rank 50 bound, process the three increasing thresholds, capping rank
51 by the rank 99 limit. Select crossings with largest original times
first. A larger original crosses at least as many remaining thresholds
as a smaller one reaching the same bound. Minimize over feasible
choices. Tests compare the result with all 256 subsets of eight
editable observations in each of 80 cases, and cover ties, equality
at both limits, paired outliers and large counters.

## Reproduction

Use the SDK in versions, initialized submodules and the repository's
Arm QEMU prerequisites. Replay with the normal schedule in the checkout.

```sh
make GUEST_OS=none qualification-trace-collector-refills-replay
make GUEST_OS=none qualification-trace-call-series-replay qualification-trace-span-call-series-replay
cargo test --locked --offline -p xtask --lib trace_series::post::
```

To repeat the live workload, use a clean disposable checkout and the
order.txt and patch archives from this directory. Set DATA to the
absolute directory containing those files. Run from the repository
root. The saved replay is pinned to the recorded binaries. Different
toolchains or build paths can change the image hashes.

```sh
set -eu
export SEL4_SDK="$MICROKIT_SDK"
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH SCHED_WORK
w=$(mktemp -d)
mkdir "$w/paired"
for p in dual8 sink8 all8; do
    gzip -dc "$DATA/$p.patch.gz" >"$w/$p.patch"
done
active=stock
restore_trace_schedule() {
    if test "$active" != stock; then
        git apply -R "$w/$active.patch"
        active=stock
    fi
}
trap restore_trace_schedule EXIT
for n in $(cat "$DATA/order.txt"); do
    p=${n%%-*}
    if test "$n" = restore; then p=stock; fi
    if test "$p" != "$active"; then
        restore_trace_schedule
        if test "$p" != stock; then
            git apply "$w/$p.patch"
            active=$p
        fi
    fi
    target=test-trace-paired
    case "$n" in *-rx) target=test-serial-rx-pressure ;; esac
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$w/$n.log" 2>&1 || rc=$?
    echo "$rc" >"$w/paired/$n.rc"
    gzip -nc "$w/$n.log" >"$w/paired/$n.log.gz"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$w/paired/$n.sha256"
done
SCHED_WORK="$w" make GUEST_OS=none qualification-trace-collector-refills-replay
```

## Results

Keep the stock schedule. All twelve ordinary boots passed the authority,
service, pressure, ordered decision, overflow, recovery and deadline
checks. None passed all six cost tests. The maximum observed ordinary
drain was 499.49 ms. Both separate RX boots passed their functional
checks. The final restoration passed and its SHA-256 matched stock-1.
Neither new profile met the predeclared condition for another 30-boot
campaign. No production or kernel code change is retained.

Each cell gives median rate loss / p99 latency increase in percent
relative to the same boot's plain arm. Negative values favor tracing.
The gate uses unrounded integer ticks. RX and restore are separate.

| Boot | Direct | Batch | Combined | Maximum drain ms |
|---|---:|---:|---:|---:|
| stock-1 | -18.53 / 5.14 | 46.95 / -12.34 | 46.02 / -12.33 | 386.97 |
| sink8-1 | -26.17 / -0.14 | 47.07 / 43.17 | 45.88 / 43 | 455.03 |
| all8-1 | 6.06 / 388.12 | 2.88 / -15.67 | 2.68 / -4.57 | 398.42 |
| dual8-1 | 3.3 / 631.21 | 47.66 / 22.92 | 46.87 / 22.89 | 352.67 |
| dual8-2 | 2.17 / 664.22 | 3 / 58.23 | 3.52 / 58.18 | 349.31 |
| all8-2 | -30.09 / -1.38 | 48.01 / 22.12 | 46.22 / 22.2 | 401.69 |
| sink8-2 | 24.17 / -1.71 | 48.81 / 22.74 | 48.56 / 22.32 | 495.48 |
| stock-2 | 4.78 / 7195.41 | 49.31 / 39.97 | 49.39 / 39.8 | 499.49 |
| all8-3 | 1.89 / -3.88 | 0.28 / 27.4 | 0.14 / 28.24 | 404.73 |
| stock-3 | 10.94 / 1.71 | 3.37 / 21.13 | 3.42 / 20.78 | 352.15 |
| dual8-3 | 37.3 / 3.18 | 0.84 / 18.77 | 0.77 / 18.76 | 356.99 |
| sink8-3 | 17.67 / -2.8 | 0.53 / 39.15 | 0.61 / 37.15 | 451.06 |
| sink8-rx | 26.99 / 109.7 | 0.88 / -59.53 | 1.06 / -49.55 | 301.05 |
| all8-rx | 14.23 / 9.76 | -3.09 / -55.32 | -1.6 / -55.11 | 299.96 |
| restore | 12.8 / -97.46 | 6.19 / 25.04 | 6.22 / 25.01 | 401.58 |

The direct limit already failed by IPC return on seven ordinary
boots. Only stock-3 had a direct miss that could be repaired by
changing post-return work alone. In four boots even reducing every
batch by up to 50 ms cannot recover both batch limits. Among the
remaining seven batch misses, at least 1 to 22 generations per boot
would need to change. The all8-2 boot required 22. This rules out
fixing that observation by addressing a handful of outliers alone.
There is no consistent benefit from reducing collector refills.

[Replay output](pilot.gz) includes the exact pilot counts and cost
ranks. The [archived shared call](call.json) and [in-place](span-call.json)
reports derive from two prior 30-boot series. In those series a reduction
of up to 50 ms per traced batch was insufficient for the batch limits on
5 and 4 boots respectively, and for the combined limits on 7 and 4.
[Historical replay](history.gz) reproduced both cost failures and
compared the previous reports byte for byte. These were offline replays.

[Negative checks](negative.txt) substituted an existing stock launch for
restore, substituted a dual image and matching hash for sink8-2, and
removed the IPC rows from all8-1. [Rank tests](rank.gz) cover the
independent subset oracle. The xtask formatting check passed. The
workspace-wide format check reported unrelated pre-existing differences
outside xtask. Those files were left unchanged.
See the [formatting paths](unrelated-formatting.txt), [host suite](host.gz)
and [xtask library](lib.gz) with 645 passed and 93 ignored.
