# Shorter collector period during serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Raw launches](paired/) · [Replay](check-quick.log.gz)

The [previous experiment](../trace-mid/) changed both IPC endpoints.
Here only the collector's MCS reservation changes from 2 ms per
50 ms to 400 µs per 10 ms. Shorter replenishment intervals could
reduce the time waiting for the collector after a wake. Smaller
budgets could also split a drain across more intervals. All three
roles retain 4% nominal CPU, 56 extra refills each and priorities
150, 225 and 235 for requester, serial and collector respectively.

## Decision

Keep the original schedule. All six launches completed 100 generations
with the original ordered approvals and denials, loss and recovery
checks and one-second deadline. Neither profile met all six strict
limits on any boot. Direct median rate loss missed twice on the
candidate and batch median rate loss missed twice. The 30-boot gate
remains open. No aggregate performance result follows.

Each pair gives median rate loss and p99 latency increase in percent.
Both must be below 5 and 10 respectively. Negative values mean faster
traced samples on that boot. The final column uses the guest 62.5 MHz
counter from the start of the traced request through drain, including
any intervening plain segment and any time descheduled.

| Launch | Direct | Batch | Combined | Maximum drain ticks |
| --- | ---: | ---: | ---: | ---: |
| stock-1 | 3.52 / 5.89 | 50.24 / 49.60 | 49.85 / 49.60 | 22259693 |
| quick-1 | 8.83 / 5.65 | −0.65 / 3.46 | −0.32 / 4.51 | 28705048 |
| quick-2 | 18.91 / −10.60 | 32.98 / 3.28 | 32.99 / 1.97 | 28315435 |
| stock-2 | 2.07 / −96.56 | 48.62 / 22.63 | 47.60 / 22.63 | 21806678 |
| stock-3 | −30.42 / 0.83 | 3.24 / 100.54 | 3.57 / 122.97 | 40346392 |
| quick-3 | −48.77 / −1.79 | 12.89 / 1.24 | 4.94 / 1.23 | 31060816 |

## Where the time went

Two additional [diagnostic boots](slices/) marked each group of 16
STATUS replies, signal entry and return. After signal return, 14
stock waits and six candidate waits reached 25 ms. They accumulated
61,116,388 and 21,383,939 ticks respectively across **all** 100 waits.
One boot per configuration cannot establish causality. The extra
counter reads may change scheduling. Host compilation on other CPUs
overlapped a diagnostic boot.

Replay ranks each traced batch through its fourth boundary against
the full plain batch. This optimistic estimate removes publication,
notification and drain after the 64th decision. On the candidate,
p99 through that boundary was 12,674,863 ticks against 9,479,163
plain, already 33.71% higher. Full traced p99 was 12,759,606 ticks.
On stock the estimated median rate loss fell from 5.83% to 2.54%.
Neither estimate changes the measured verdict. These guest intervals
cannot identify specific kernel replenishment events.

## Validation

Replay checks the loader and OS digests, schedule and refill receipts,
timing rows, command statuses and recomputed results. The independent
[RX run](paired/rx.log.gz) verified 41,608 bytes, 1,300 malformed
request denials and four TX checkpoints. The [first replay](rxcheck.log.gz)
incorrectly required fixed pool exhaustion on RX. The corrected reader
checks the RX workload separately, including authority, exact schedule,
TX order and host burst count. Its timing does not enter the comparison.

The [new parser test](noncanonical.log.gz) exposed acceptance of
`+15` in a signal timestamp. The [rerun](canonical.log.gz) rejects
signed or zero-padded fields in either slice format and limits the
field count before allocation. Historical joint, mid, fixed, blend
and duo replays and [host tests](host2.log.gz) cover regression.

## Reproduce

Start two clean worktrees at b7d102fa with the [lab setup](../../runbook.md).
Use QEMU 10.2.1 Arm virt, one Cortex-A57 TCG CPU and release Microkit
2.3.1-agentos-e60776ac-cr2. On this shared i9-14900KF apply the patch
only to the candidate. PROOF is the absolute directory of this document.
Run each target separately. Capture the combined output, exit status and
image digest immediately after each launch.

    gzip -dc "$PROOF/quick.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

Use table order, then substitute test-trace-slices once per tree, stock
first. Finish with test-serial-rx-pressure on the candidate. From the
retained branch without the experimental patch run the following.

    make qualification-trace-quick-replay
    make qualification-trace-joint-replay qualification-trace-mid-replay qualification-trace-fixed-replay
    make qualification-trace-blend-replay qualification-trace-duo-replay
    taskset -c 16-23 make test-host
