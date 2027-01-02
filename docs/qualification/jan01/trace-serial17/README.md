# Serial service at 17 ms under paired trace pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Lab patch](trial.patch.gz) ·
[Reader](../../../../xtask/src/qualification/trace_frame_five.rs)

The [collector comparison](../trace-all25/) left direct latency
misses already present at STATUS return. Here only the serial
reservation changes from 1000/25000 to 680/17000 µs. The new period
does not evenly divide either the requester (1000/25000) or collector
(2000/50000) period. This tests a different burst and refill interval
together. MCS does not guarantee periodic wakes or a particular phase.
All three active contexts keep 4% each and the same refill count,
flags and priorities. The timed requester, serial and collector ELF
digests must match across all six launches.

One QEMU Arm virt vCPU runs seL4 MCS. Each boot alternates plain and
traced arms over 100 generations under pressure. Direct times one
STATUS. Batch includes 64 decisions with four denials and charges the
traced arm for draining both records. Combined ranks the within-generation
sums. The 62.5 MHz clock includes scheduling and host delays. IPC_PAIRS
counts direct IPC intervals reaching 17 or 25 ms in each pair, ordered
neither, traced only, plain only, both. These are elapsed times and do
not count refills or measure CPU time. Each comparison uses the same
boot's plain arm. There is no pooling across launches.

## Reproduce

    unset SCHED_WORK SERIAL17_SCREEN
    make GUEST_OS=none qualification-trace-serial17-replay
    make GUEST_OS=none qualification-trace-serial17-screen
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

For fresh captures follow the [lab setup](../trace-frame-five/) at
[base](base) with the [toolchain](versions). Build paths affect image
hashes. Use a clean disposable lab. From the reporting checkout run

    export SEL4_SDK="$MICROKIT_SDK" CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-serial17-live \
        TRACE_FRAME_LAB="$lab" SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-serial17-replay SCHED_WORK="$work/live"

The [initial preflight](preflight.gz) failed before launch. Its count
of changed lines omitted the lab harness schedule string. The corrected
check requires all six changes and a byte comparison with the derived patch.

## Decision

Reject serial17. [Live](live.gz) and [replay](replay.gz) passed the
protocol, order, identity, RX and restored stock checks. The
[screen](screen.gz) failed with exit 2. The candidate passed 0/3
and the control passed 1/3. No production change or 30-boot claim.

[Measured costs](costs.jsonl) are median throughput loss / p99 growth
in percent. Each pair must be strictly below 5 / 10 before rounding.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| serial17-1 | 4.27 / 2.93 | 22.13 / 9.97 | 20.33 / 9.03 |
| mid-1 | 1.24 / −4.84 | 4.06 / 13.92 | 4.16 / 23.64 |
| mid-2 | 3.12 / −6.51 | 1.95 / 0.66 | 1.91 / 28.75 |
| serial17-2 | 6.26 / −8.45 | 18.42 / 36.43 | 18.48 / 36.41 |
| serial17-3 | 5.68 / −28.87 | 24.04 / −24.66 | 19.92 / −21.14 |
| mid-3 | 0.41 / −1.97 | 2.43 / 0.55 | 2.24 / 0.60 |

All candidate direct p99 checks passed. Only one of 300 traced direct
IPC intervals reached 17 ms. The two direct median misses disappear
when reranking only through IPC return against unchanged plain totals.
Post-return time includes scheduling. Even eliminating it at fixed
batch measurements leaves **three batch median failures**. The largest
pending interval was 41,092,477 ticks (657.48 ms). The pending window
also includes intervening plain work, so it cannot identify collector
cost alone. The mid-2 combined p99 miss despite both individual passes
illustrates why the combined gate must remain independent.

The [first replay](unwired.gz) returned zero after patch checks alone.
The missing six PILOT rows exposed the omitted shared Make recipe.
After wiring both targets, the replay required one exact Rust test and
emitted all six measurements. Replacing serial17-2.log.gz with
serial17-1.log.gz in a scratch copy and replaying with that SCHED_WORK
[failed](duplicate.gz) on duplicate guest timings. The [all25](prior.gz)
and [mid](mid.gz) replays still pass. [Host tests](host.gz) passed
including 751 xtask library tests with 213 ignored. They reject altered
budgets, periods, swapped roles and private images relabelled as stock.
