# Separate plain and traced STATUS loops

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Tools and base](versions.txt) ·
[Experiment](loops.patch.gz) · [Run order](order.txt) · [Raw captures](paired/)

**Keep the stock requester.** All six Arm virt boots completed 100
generations each, including 78,000 timed STATUS calls in total. The
three experimental boots each missed the batch p99 target. No new
30-boot campaign was warranted.

## Experiment

The stock loop branches after every validated reply to decide whether
to store the outcome. The candidate chooses once after the starting
counter read, specializing the same inline code for each mode. Both
paths send all eight words, validate every reply and check each denial.
The traced path still records 64 ordered outcomes and shares a wake
with the direct event. Pressure, authority, scheduling, collector loss,
recovery and the one-second deadline remain unchanged.

In the [original executable](stock-1.asm.gz), 0x4025b0 tests the mode
after the STATUS call at 0x4024ac. In the [candidate](loops-1.asm.gz),
0x40242c selects the loop. The plain syscall is at 0x402498 and the
traced syscall at 0x402618. Only the traced loop stores the decision
at 0x4025c0. Object text rose from [26,057](stock-1.size) to
[26,425](loops-1.size) bytes. Code placement and host contention can
affect the single Cortex-A57 TCG vCPU. These trials cannot assign
elapsed time to individual instructions or predict physical latency.

Each cell gives median rate loss / p99 latency increase as percentages
from 62.5 MHz guest ticks. Both must be strictly below 5 / 10. Negative
values favor the traced arm. The separate RX run checks both bursts,
refusal and recovery and contributes no performance samples.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|stock-1|−12.77 / 1.08|40.76 / 3.60|20.00 / −0.68|
|loops-1|−26.03 / −0.66|2.94 / 22.15|3.95 / 22.26|
|loops-2|−0.94 / 11.03|46.27 / 24.40|4.42 / 24.39|
|stock-2|11.13 / 0.25|49.27 / 45.49|49.22 / 48.07|
|stock-3|1.62 / −5.85|1.74 / 51.23|−0.22 / 51.30|
|loops-3|22.71 / 3.78|47.51 / 18.00|46.88 / 17.98|

## Authority evidence

The [order test](order-test.patch.gz) swaps eight pairs of receipts
in a recorded boot while preserving the final launcher verdict and
every marker count. The previous reader [accepted all eight](before.gz).
The [updated test](after.gz) requires each altered boot to lose its
authority credit. See the [criteria](order-criteria.txt) and the
[reader](../../../../xtask/src/cmd_test.rs).

The [parent](../../../../tests/child-spawn/parent_pd.c) finishes its
pressure probes before the negative endowment test. The
[root task](../../../../kernel/agentos-root-task/src/main.c) reports
handler installation before replying to the successful spawn request.
The parent reports withdrawal of the gift mapping and slot before
the response verdict, then prints the capability entry and ledger
summary. Root must install the handler before reporting the fault.
Its fault report can interleave with the parent's later output.
This check validates the serial evidence. It cannot independently
enumerate kernel capabilities or prove when a mapping disappeared.

## Regression and reproduction

Both [withheld read](test-child-spawn.gz) and [late write](test-child-late-write.gz)
passed on QEMU. The fault report followed the parent's response verdict
in both. In loops-1 the report preceded the handoff. A separate stock
[paired boot](test-trace-paired.gz) passed the protocol under the revised
reader and missed costs in all scopes (direct 26.12 / −2.50, batch
0.38 / 50.63, combined 0.96 / 50.71). It is outside the six-run comparison.

All 31 [replays](targets.txt) passed consistency checks. The
[transcript](regress.gz) also reproduces the prior 30-boot cost failure.
The [xtask suite](tests.gz) passed 686 tests with 75 ignored and the
[host suite](host.gz) passed.

Use the four-board SDK in versions.txt. For the live comparison, use
two disposable checkouts at the recorded base. Apply the decompressed
loops.patch.gz with git apply only in the experimental tree. Follow
order.txt, running the first command for each paired boot and the second
for RX on the experimental tree. Use the current tree for the rest.
To reproduce the original authority failure, apply the decompressed
order-test.patch.gz alone on the base and run the filtered cargo test.

```sh
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

cargo test --locked --offline -p xtask --lib current_authority_must_be_in_the_serial_stream
make GUEST_OS=none qualification-trace-unswitch-replay qualification-trace-call-series-replay
make -j1 test-child-spawn test-child-late-write test-trace-paired QEMU_TEST_TIMEOUT=300
cargo test --locked --offline -p xtask
make test-host BUILD_TMP_DIR="$(mktemp -d)"
```
