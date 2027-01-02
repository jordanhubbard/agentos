# Requester replenishment under serial trace pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) · [Criteria](criteria.txt) · [Private patch](trial.patch.gz) · [Order](order) · [Tools](versions)

The [previous writer](../../jan01/trace-midcarry/) missed all direct
median targets. Its second boot already crossed the p99 limit at STATUS
return in three generations. Keep the original application code from
the [25 ms trial](../../jan01/trace-frame-mid/) and change only the
requester's budget and period. An earlier refill might reduce time
waiting for the requester to run. A smaller burst might also interrupt
a batch more often. Guest elapsed ticks alone cannot identify a refill.

| Role | Control µs | Trial µs | Priority |
|---|---:|---:|---:|
| Requester | 1000/25000 | 800/20000 | 150 |
| Serial | 1000/25000 | 1000/25000 | 225 |
| Collector | 2000/50000 | 2000/50000 | 235 |

The older req20 profile used a 50 ms serial service. It cannot substitute
for this trial. All three active scheduling contexts retain 4% bandwidth,
56 extra refills and zero flags. The reservation change affects both arms.
Each boot alternates plain and traced order over 100 generations under
pool exhaustion on a single emulated Arm core with seL4 MCS. Every arm
executes one direct STATUS and a 64-call batch containing four denials.
The direct publication shares the batch wake. The timed batch includes
drain, and pending time includes intervening plain work. Pair by generation
before ranking combined durations. Compare each traced arm only with
its own plain baseline for the decision.

## Reproduce

Use the [frame lab prerequisites](../../jan01/trace-frame-five/) and a
dedicated clean launch clone at [base](base). Its absolute path enters
debug information, so a new host may need separate image identity review.
Never repurpose an active checkout. The reporting checkout starts at
[parent](parent). Archived replay and screening need no running VM.

    export SEL4_SDK="$MICROKIT_SDK" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    unset SCHED_WORK RQ20_SCREEN
    make GUEST_OS=none test-trace-rq20
    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-rq20-live \
        TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-rq20-replay SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-rq20-replay
    make GUEST_OS=none qualification-trace-rq20-screen

The Make guard reconstructs the private patch from the control and checks
the two schedule labels, the budget and period assignments and both
binding checks. The replay shares one variant list for schedule recognition,
plain comparisons and arm order. It checks private image identities,
application digest reports, the launch order, timing uniqueness, receive
pressure and stock restoration. Replay success and cost acceptance are
separate results.

## Results

Median throughput loss / p99 latency increase, percent. Each cell must
stay strictly below 5 / 10 before rounding. Both costs compare 100 guest
samples per arm at 62.5 MHz. Negative means the traced arm did better.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| rq20-1 | 2.37 / 14.13 | 16.35 / 73.40 | 17.71 / 77.89 |
| mid-1 | 11.47 / 2.33 | 10.97 / 10.57 | 20.04 / 10.53 |
| mid-2 | 5.62 / −0.80 | 3.48 / 14.33 | 5.14 / 14.36 |
| rq20-2 | −0.40 / 27.12 | 6.95 / −9.06 | 12.06 / −9.05 |
| rq20-3 | −1.20 / −50.77 | 5.78 / 8.13 | 5.57 / 8.13 |
| mid-3 | 0.98 / −75.56 | 1.95 / −11.83 | 2.23 / −11.86 |

Reject the candidate. It missed batch and combined median rate on every
boot despite passing direct median rate on all three. The control passed
all costs only on its third boot. The lower absolute traced direct p99s
of the first two trials relative to their controls are insufficient:
their own plain p99s also fell. A cross-boot comparison would disguise
the paired misses.

[Measured values](costs.jsonl) and [replay](replay.gz) show that the
two direct p99 failures were already determined by STATUS return.
Generations 37 and 79 exceeded the direct ceiling in trial 1, and
29 and 71 did in trial 2. All four were traced-first. This is too few
events to attribute a cause. The direct IPC interval includes scheduling
and emulation delays. Removing publication time alone with those intervals
fixed would still fail both checks.

The exploratory BATCH_BANDS reports count durations within ±1 ms of
20, 25, 40 and 50 ms in that order. Across the three candidate boots,
48 of 300 plain batches and 9 of 300 traced batches fell near 25 ms,
versus 188 and 146 on the control. At 40 ms the candidate counts were
17 and 40. The counts describe elapsed time and do not identify which
component was running. The extra IPC_20MS report covers only direct
calls. Only one candidate pair reached 20 ms on either arm and both
arms did so in that generation.

## Validation

* All eight [launches](live.gz) returned zero, including RX and the
  unpatched final boot. All six timed ELF digest triples matched. The
  lab worktree was clean after the last launch. [Dry runs](routes) check
  which base path Make selects for the new and three older targets.
* [Export replay](archive.gz) using the paired files from the Git index
  gave byte-identical PILOT rows to live-directory replay. The
  [cost screen](screen.gz) exited 2 with 0/3. Copying the first candidate
  transcript over the second in a disposable directory caused
  [duplicate guest timing rejection](duplicate.gz), exit 2.
* [Prior replays](prior.gz) passed for serial17, serial32, midcarry,
  midfifo and all25. [Host checks](host.gz) passed including 759 focused
  xtask tests with 217 ignored. The endpoint test checks both RX and
  timed images against modified budgets, periods and switched roles.

    make GUEST_OS=none qualification-trace-serial17-replay qualification-trace-serial32-replay \
        qualification-trace-midcarry-replay qualification-trace-midfifo-replay qualification-trace-all25-replay
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

No production schedule change, hardware result or new 30-boot claim.
The [previous failed campaign](../../dec29/trace-bounded/) remains open.
