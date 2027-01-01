# Serial replenishment and long STATUS calls

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Boot order](order) · [Launch revision](base) ·
[Reader parent](reader) · [Toolchain](versions)

## Experiment

The [previous diagnostic](../trace-deep-phases/) left four of six
instrumented boots outside batch limits even with no cost after
decision 64. Test whether giving the serial service a shorter
replenishment period helps with long calls. Use the grouped collector
and the same requester, serial and collector binaries for the six
timed boots. The [trial](trial.patch.gz) changes serial budget and
period together relative to [deepgroup](../trace-deep-group/).

| Profile | Requester µs | Serial µs | Collector µs |
|---|---:|---:|---:|
| deepgroup | 4000/100000 | 2000/50000 | 2000/50000 |
| serial20 | 4000/100000 | 800/20000 | 2000/50000 |

Each active scheduling context retains nominal 4% utilization, 56
extra refills and zero flags. Priorities remain 150/225/235. Keep
one Arm virt TCG vCPU and 100 generations with the private pool
exhausted. Each arm issues one direct STATUS plus 64 batch calls with
four denials. The order alternates. One wake covers both records.
The one-second deadline starts before the traced direct call and
includes any intervening plain work through drain. Guest ticks at
62.5 MHz include descheduling and host delay. A period is no guarantee
of elapsed time or an explanation of a particular long call.

## Reproduction

Follow the [isolated lab procedure](../trace-asymmetric/#reproduction)
with this order, launch revision, SDK and tool versions. For deepgroup
use ../trace-deep-group/trial.patch.gz. For serial20, rx and spans
apply the local trial.patch.gz. Use test-serial-rx-pressure for rx,
test-trace-slices for spans and test-trace-paired otherwise. Reverse
each patch before the next boot. Run restored on the clean lab.

Save each log, status and image receipt as in that procedure.
After QEMU reports its PID and before the next build, also run

```sh
sha256sum _build/qemu_virt_aarch64/{agentos.img,serial_pd.elf} >"$SCHED_WORK/paired/$n.service"
```

After the boot, before reversing the patch, record

```sh
sha256sum _build/qemu_virt_aarch64/{child_spawn_parent,log_drain}.elf >"$SCHED_WORK/paired/$n.elf"
```

Use llvm-objdump -d on child_spawn_parent.elf for the first timed
boot of each profile. The reader checks exact builds and assumes
trusted local storage. Unset SCHED_WORK in this checkout for the saved
evidence or point it at a new capture with matching builds.

```sh
make GUEST_OS=none qualification-trace-serial20-replay
make GUEST_OS=none qualification-trace-serial20-screen
cargo test --locked --offline -p xtask --lib serial20::
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Ordinary costs

Each pair shows median rate loss / p99 growth in percent. Require
strictly below 5% / 10% before rounding in every scope and boot.
Negative values indicate higher rate or lower latency.

| Boot | Direct | Batch | Combined | Max drain ms |
|---|---:|---:|---:|---:|
| deepgroup-1 | -1.29 / 8.36 | 3 / 25.88 | 4.35 / 25.88 | 389.58 |
| deepgroup-2 | 1.66 / 687.4 | -3.04 / 1.24 | 1 / 1.23 | 133.36 |
| deepgroup-3 | -4.3 / -97.43 | 5.77 / 24.15 | 5.1 / 6.15 | 98.72 |
| serial20-1 | 7.43 / -1.99 | 2.79 / 19.6 | 3.49 / 19.5 | 400.48 |
| serial20-2 | 6.86 / -5.84 | 3.78 / 126.37 | 3.99 / 99.63 | 520.86 |
| serial20-3 | 9.25 / 3.82 | 32.11 / 23.64 | 31.01 / 23.52 | 141.28 |

No boot met all six limits. The 20 ms image met direct p99 three
times but missed direct rate and batch p99 every time. Both profiles
used byte-identical requester, serial service and collector ELFs.
These pilots leave the production defaults unchanged.

## Independent instrumented measurements

Use the three grouped [50 ms diagnostic boots](../trace-deep-phases/)
as historical references. Their clocks, probes and reservation sizes
match the control. They were taken separately. The new spans boots
use the 20 ms service. Neither set contributes ordinary timing samples.

Count STATUS intervals at least 25 ms long. Each histogram counts
batches containing 0 / 1 / 2 / 3 / 4 or more such calls. First and
second count long calls according to when the traced batch ran.
Ranks report long calls at traced total batch ranks 50 / 51 / 99,
breaking duration ties by generation. The original receipts give
class sums, peaks and counts. They do not give exact call indices.

For each class with n calls, k long calls, total T, peak P and threshold
L in ticks, the long calls consume at least the larger of
P + (k−1)L and T − (n−k)(L−1), and at most the smaller of kP
and T − (n−k). Subtract k from each bound to leave one tick per long
call. With k zero the credit is zero. Add the bounds for permitted and
denied classes independently within each generation. Ignoring group
placement can widen the range.

The last columns apply the [same cap search](../trace-deep-phases/)
to those two credit estimates, holding plain and direct times fixed.
Each number is the minimum uniform savings cap in ticks for both
batch and combined costs. A dash means impossible for that estimate.
The model includes time spent off CPU and does not predict actual
savings or change any measured verdict.

| Diagnostic | Plain histogram | Traced histogram | First / second | Ranks | Lower credit | Upper credit |
|---|---|---|---:|---:|---:|---:|
| deepgroup-1 | 66/24/5/3/2 | 65/22/6/6/1 | 26/30 | 0/0/3 | 2719390 | 2719390 |
| deepgroup-2 | 75/24/1/0/0 | 72/28/0/0/0 | 9/19 | 0/0/1 | 1296387 | 1296387 |
| deepgroup-3 | 52/35/9/3/1 | 46/43/8/3/0 | 26/42 | 1/1/3 | 2464561 | 2464561 |
| spans-1 | 91/9/0/0/0 | 88/12/0/0/0 | 6/6 | 0/0/1 | — | — |
| spans-2 | 97/3/0/0/0 | 96/4/0/0/0 | 3/1 | 0/0/1 | — | — |
| spans-3 | 94/6/0/0/0 | 95/5/0/0/0 | 2/3 | 0/0/0 | — | — |

Across 19,200 traced batch calls in each set, long intervals fell
from 152 to 21. At 50 ms, 24 traced batches had multiple long calls.
At 20 ms none did. Yet total traced time inside STATUS was 9.553804 s
and 9.575766 s respectively. After observing the first shorter-period
diagnostic, we added a secondary count of batches whose largest call
took at least 15 ms and less than 25 ms. This rose from 28 to 194.
That count is exploratory. These observations identify a shift in
duration distribution without establishing its cause.

Even the optimistic upper credit for calls reaching 25 ms leaves
all three new instrumented runs outside batch or combined limits.
The earlier 50 ms measurements allow finite caps. The two groups
need different explanations. A follow-up should distinguish serial
execution from scheduling and host delay within the many shorter
calls before changing the service reservation again.

## Validation

All 11 [QEMU launches](paired/) passed protocol including RX and
restored stock. [Replay](replay.gz) passed. The [screen](screen.gz)
rejected the measured costs with Make status 2. [Host tests](host-final.gz)
passed with 691 focused tests and 181 ignored. [Guards](guard.gz)
reject private images with relabelled schedules. The [unit check](unit.gz)
enumerates 4,096 small call sets. [Rank tests](positions.gz) cover
ties and arm order. The final host suite also checked both boundaries
of the secondary interval. [Prior replays](regress.gz) covered deep-group,
deep-phases, asymmetric, joined and offset during development.

Three replay challenges used fresh SCHED_WORK copies of paired.
Changing the first digit of the service hash on line two of
serial20-1.service failed the [service check](service.gz). Replacing
deepgroup-1 with the [previous series](prior.gz) under the same image
pin failed the uniqueness check. Copying spans-1 over spans-2 failed
on [reused diagnostic timing](repeated.gz). All three returned Make
status 2. No production configuration change, new OS gate, physical
qualification or 30-boot claim.
