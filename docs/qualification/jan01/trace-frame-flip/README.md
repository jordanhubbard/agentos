# Does direct call order explain the serial20 tail?

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Versions](versions) ·
[Reader](../../../../xtask/src/qualification/trace_frame_flip.rs)

In the [period comparison](../trace-frame-period/) all six traced
direct crossings on serial20 had traced first, on odd generations.
This rotation holds register STATUS, grouped output and the serial20
schedule fixed. Both variants use identical serial and collector ELFs.
The [flip patch](flip.patch.gz) includes the schedule, service changes
and a diagnostic requester. It reverses only direct order and accounts
for this order in the deadline check. Batch still runs traced first on
odd generations. Under reversal neither plain interval intervenes on
odd generations and both intervene on even ones. The one-second check
includes all intervening work through drain.

Each Arm virt TCG boot alternates for 100 generations. Each arm has
50 first and 50 second direct calls. Long means at least 1,562,500
ticks at 62.5 MHz in the direct IPC interval. The crossing test instead
uses each boot's own plain direct p99 and the strict 10% growth limit.
These elapsed intervals include scheduling effects.

## Results

[Full rows](results.jsonl) from [replay](replay.gz). Cells below give
median rate loss / p99 latency growth in percent. Negative values
indicate improvements. Strict limits are below 5 / 10 in every column.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| normal-1 | 7.87 / 0.84 | 4.56 / 16.72 | 4.82 / 7.85 |
| flip-1 | -0.09 / -4.49 | 6.07 / 35.55 | 5.43 / 24.17 |
| flip-2 | -0.85 / -24.15 | 5.86 / 9.62 | 4.08 / 9.60 |
| normal-2 | 0 / 4.90 | 6.81 / 64.32 | 4.82 / 64.25 |
| normal-3 | 3.47 / 20.24 | 3.10 / -0.26 | 4.31 / 18.57 |
| flip-3 | -1.98 / -88.93 | -0.01 / 40.49 | -0.51 / 49.17 |

Only normal-1 and flip-1 had a long IPC, one plain first each.
No traced direct IPC reached 25 ms. The ordinary runs crossed their
direct thresholds by IPC return in generations 23, 100 and 1/36/82
respectively. That includes two first and three second positions.
There were no additional crossings after return and none in the
reversed runs. A single crossing need not move rank 99 over the limit.
The previous first-only pattern did not reproduce. This small sample
cannot establish causality. All reversed runs missed a batch cost.
Zero of six passed all costs. No promotion or 30-boot credit.

## Reproduction

Use the [lab setup](../../dec31/trace-asymmetric/) with a separate clean
clone at [base](base) for the live target. The [reader parent](reader)
predates these reporting changes. Use the current reporting checkout.
The normal patch combines the [schedule](../../dec31/trace-serial20/)
and [register operations](../../dec31/trace-status-frame/). The lab
target reverses each patch. Check checkout state after interruption.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK
    test -f Cargo.lock || cargo generate-lockfile --offline
    make GUEST_OS=none qualification-trace-frame-flip-replay
    out=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-frame-flip-live TRACE_FRAME_LAB="$lab" SCHED_WORK="$out/live"
    make GUEST_OS=none qualification-trace-frame-flip-replay SCHED_WORK="$out/live"

[Live](live.gz) completed including the matching stock image. Other
tests ran concurrently on CPUs 20,22,24,26. The [first guard](guards.gz)
expected an ordinary marker before reading the diagnostic suffix.
The [corrected reader](guards2.gz) checks the exact diagnostic marker
before common checks. The [prior replays](prior.gz) for invert,
cross-order and frame-period passed, as did make GUEST_OS=none test-host
-j4 ([log](host.gz), xtask library 724 passed, 200 ignored).
Two disposable copies of the receipts were altered separately.
Replacing flip-1.elf with normal-1.elf [failed identity](swapped.gz).
Copying flip-1.log.gz over flip-2.log.gz [failed uniqueness](duplicate.gz).
Both returned Make exit 2. No production code or physical tests here.
