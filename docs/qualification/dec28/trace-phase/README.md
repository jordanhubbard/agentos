# Separating requester and service periods

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance](criteria.txt) · [Tools](versions) · [Launch log](launches) ·
[Measurements](paired/)

The [retry observer](../trace-all-wakes/) located long requester
eligibility waits. A [40 ms requester](../trace-requester-cross/) and
50 ms service have a common multiple of 200 ms. This [37 ms trial](phase.patch.gz)
moves that multiple to 1,850 ms. The question is whether reducing the
frequency of nominal alignment helps under the same workload.
The MCS releases follow actual consumption. There is no assumption
of synchronized periodic releases, and guest elapsed time includes
descheduling. The changed burst size and period cannot be separated.

The [control patch](../trace-requester-cross/cross.patch.gz) gives
the requester 1,600 µs every 40,000 µs and eight extra refills. The
trial uses 1,480 µs every 37,000 µs with the same eight extra refills.
Stock uses 2,000 µs every 50,000 µs with 56 extra refills. All are
4% reservations. The serial service and collector retain the stock
reservation, priority, flags and refills. The patches are confined
to the experiment and the matching launcher's schedule assertions.
There are no changes to service frames, IPC rights, kernel, writer,
collector, timing boundaries or admission limits.

Each ordinary QEMU Arm virt boot measures 100 alternating generations
with one STATUS call and a 64-call batch in each arm at 62.5 MHz.
The [offline reader](../../../../xtask/src/qualification/trace_phase.rs)
uses signed within-generation differences for the elapsed-time
diagnostic. It bins each nonzero absolute difference once. The bin
index combines bit 1 for 37 ms, bit 2 for 40 ms and bit 4 for 50 ms.
Each bit means within one millisecond inclusive of a positive integer
multiple. Bin zero is unmatched. Ties are separate. For example a
200 ms delta lands in bin 6. Counts cannot establish the reason for
any delay. The qualification test still uses the original full
measurements and strict per-boot thresholds.

## Repeat

    make GUEST_OS=none qualification-trace-phase-replay
    make GUEST_OS=none qualification-trace-phase-screen

Replay checks the pins, pressure, loss, recovery, decisions, deadlines,
timing ranks, mismatched profiles and mutations of the budget, slot order
and refill counts. Screen additionally requires all three ordinary trial
boots to meet the original cost limits. RX and restoration remain separate.

For live tests use a clean disposable initialized checkout of the base
in versions with the four-board SDK exported as MICROKIT_SDK and SEL4_SDK.
Set DATA to an external copy of this directory with its sibling
trace-requester-cross. The two temporary patches adjust only the pressure
reservation and its required schedule receipts. Use a new scratch directory
on local storage and adjust CPU affinity for the test host. Start in the
repository root. The trap reverses only the active experiment.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
unset AOS_TRACE_BATCH AOS_SCHED_PROBE AOS_SCHED_OUT SCHED_WORK
scratch=$(mktemp -d)
w="$scratch/results"
mkdir -p "$w/paired"
gzip -dc "$DATA/../trace-requester-cross/cross.patch.gz" >"$scratch/cross.patch"
gzip -dc "$DATA/phase.patch.gz" >"$scratch/phase.patch"
order=$(cat "$DATA/order.txt")
active=stock
restore_trace_schedule() {
 if test "$active" != stock;then git apply -R "$scratch/$active.patch";active=stock;fi
}
trap restore_trace_schedule EXIT
for n in $order;do
 p=${n%%-*}; if test "$n" = restore;then p=stock;fi
 if test "$p" != "$active";then
  restore_trace_schedule
  if test "$p" != stock;then git apply "$scratch/$p.patch";active=$p;fi
 fi
 target=test-trace-paired
 case "$n" in *-rx) target=test-serial-rx-pressure;;esac
 echo "$n $(date -u +%FT%TZ)"|tee -a "$w/launches"
 rc=0
 timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$scratch/$n.log" 2>&1 || rc=$?
 echo "$rc" >"$w/paired/$n.rc"
 gzip -nc "$scratch/$n.log" >"$w/paired/$n.log.gz"
 sha256sum _build/qemu_virt_aarch64/agentos.img >"$w/paired/$n.sha256"
 tail -2 "$scratch/$n.log"|cut -c1-160
 if test "$rc" != 0;then exit "$rc";fi
done
```

## Results

**Retain stock.** All nine ordinary boots passed protocol, IPC,
pressure, ordering, recovery and deadline checks. The longest observed
direct-to-drain interval was 504.87 ms against the 1 s deadline.
Every boot missed batch p99. [Replay](replay.gz) passed and the
[performance screen](screen.gz) returned Make status 2 with 0/3
candidate passes. No fresh 30-boot campaign was warranted.

Each entry is median rate loss / p99 increase in percent. Negative
indicates improvement. The strict limits are below 5 / 10 on every
scope. The wall clock and guest clocks include host load effects.

| Ordinary boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | −53.4 / 9.3 | 2.9 / 21.6 | 3.7 / 41.4 |
| stock-2 | 14.4 / 1.5 | 27.3 / 44.2 | 27.7 / 20.6 |
| stock-3 | 13.9 / 2.8 | 4.1 / 50.1 | 30.2 / 50.0 |
| cross-1 | −20.1 / 35.5 | 27.1 / 45.0 | 27.2 / 42.5 |
| cross-2 | −1.4 / 5.3 | 31.2 / 27.0 | 33.7 / 27.0 |
| cross-3 | −16.2 / −12.5 | 38.6 / 39.1 | 38.8 / 39.1 |
| phase-1 | −17.7 / −16.7 | 34.2 / 26.3 | 31.6 / 26.3 |
| phase-2 | −13.7 / −65.5 | 23.2 / 32.0 | 23.2 / 31.7 |
| phase-3 | 27.0 / −51.4 | 31.2 / 35.9 | 30.9 / 36.0 |

Summing both directions of PERIOD_OFFSETS for batch differences,
only 11 of 300 candidate pairs landed exclusively near multiples of
37 ms. Seventeen landed near 40 ms despite the absence of a 40 ms
requester. Four landed near 50 ms and 268 were unmatched. The
40 ms control itself had 13 exclusive 40 ms matches and 11 exclusive
37 ms matches. The elapsed differences provide weak evidence for
attributing a miss to a specific replenishment. Use actual kernel
eligibility records to investigate scheduling.

The [RX trial](paired/phase-rx.log.gz) verified 41,608 bytes, 1,300
rejections and four TX checkpoints. It missed direct p99 and both
batch and combined rate limits. The [restoration](paired/restore.log.gz)
passed functional checks and matched the original stock image exactly.
[Host tests](host.gz) and formatting passed.
The [library](lib.gz) passed 649 tests with 100 ignored. [Regression](regression.gz)
includes policy and prior replays. Repeat with

    cargo fmt -p xtask -- --check
    cargo test --locked --offline -p xtask --lib
    make test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none qualification-trace-requester-cross-replay qualification-trace-all-wakes-replay qualification-trace-request40-replay policy-check
