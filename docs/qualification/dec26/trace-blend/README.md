# IRQ scheduling context binding with a longer requester period

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Private patch](blend.patch.gz) ·
[Boot records](paired/) · [Replay](replay.log.gz)

Keep the active production schedule. All six paired boots passed
functional checks. One control and zero candidates passed all costs.
The candidate missed the direct median in the first two boots and
batch median in the last two. It did not qualify for the 30-boot run.

The [IRQ trial](../../dec25/trace-donor/) had passed batch costs
three times while missing direct p99. The [scaled requester](../../dec25/trace-scaled/)
passed direct costs three times with batch misses. Here the requester
uses 8 ms per 200 ms, 248 extra refills and 3 KiB more scheduling
context storage. Serial and collector each retain 2 ms per 50 ms
and 56 extra refills. All three retain 4% nominal shares, zero flags
and priorities 150, 225, 235. After active startup root binds the
serial scheduling context to its sole IRQ notification. Only successful
binding and the expected role counts allow the distinct schedule
receipt. These logs cannot establish which context financed an individual
dispatch or safety under hostile caller exhaustion.

## Results in launch order

Cells show median rate loss and p99 increase in percent. Negative means
faster in that sample. Require strictly below 5 and 10 respectively in
all three columns. The final column includes the intervening plain
operation and all scheduling delay until drain, in 62.5 MHz guest ticks.
Each boot has 100 generations under fixed child pool pressure.

| Boot | Direct | Batch | Combined | Maximum drain interval |
|---|---:|---:|---:|---:|
| stock-1 | 3.14 / 15.82 | 1.16 / 24.69 | 0.09 / 24.64 | 28,077,990 |
| blend-1 | 29.02 / −93.65 | −8.58 / 48.17 | −8.09 / 48.12 | 36,771,488 |
| blend-2 | 7.00 / 305.79 | 19.05 / 0.51 | 26.51 / −47.87 | 25,412,026 |
| stock-2 | −4.98 / 7.84 | 3.11 / −2.53 | 2.59 / −2.56 | 19,310,384 |
| stock-3 | −2.92 / 1592.22 | −0.96 / −41.31 | −1.44 / −6.62 | 6,144,890 |
| blend-3 | 2.46 / −3.38 | 15.38 / 0.06 | 13.64 / 0.05 | 25,058,524 |

The longest interval was generation 60 in blend-1, about 588 ms
of the one-second deadline. The plain batch alone took 12,521,760 ticks
and the traced batch through drain took 24,241,849. Even removing all
traced post-return work with measured IPC times fixed leaves 19.18%
direct rate loss on blend-1 and 230.36% direct p99 increase on blend-2.
This arithmetic cannot predict rescheduling. No host-time correction or
sample deletion is applied.

The [separate receive boot](rx.log.gz) verified 41,608 bytes under
pressure, 1,300 malformed request rejections and four TX checkpoints.
It provides no cost sample. No physical board was used.

## Reproduce

Start at af26bf9c with separate private Arm trees and the
[paired lab prerequisites](../trace-tags/). Arm virt, one Cortex-A57,
2 GiB, QEMU TCG, release MCS, shared i9-14900KF host. The private build
copies differed from the baseline also in unused CM5 Make rules and
an offline Rust replay module. Neither enters the guest images. Apply
only to the experimental copy, with PROOF pointing here.

    gzip -dc "$PROOF/blend.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

Repeat the paired command and digest in the table order, then run
`make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300` on the
experimental copy. From the evidence checkout run
`make qualification-trace-blend-replay`. Replay checks pinned image
identities, scheduling receipts, timing rows and drain intervals. It
rejects removal of IRQ evidence and changes to refill counts, flags,
period or priorities. Passing replay preserves cost misses.

## Conflicting configuration evidence

The earlier checks accepted an extra IRQ binding marker alongside a
valid configuration. On af26bf9c apply the [test patch](conflicts.patch.gz)
and run the command below. The [failure](before.log.gz) lists ten
pressure and six ordinary false acceptances. It tests each marker
before and after the valid record. The current checks [reject all
conflicts](after.log.gz), including short parent periods and lab
overrides, while retaining both positive profiles.

    cargo test --offline --locked -p xtask --lib conflicting_root_schedules_cannot_qualify
    make qualification-trace-tags-replay
    make qualification-trace-joint-replay
    make test-host REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"
    make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    make -j4 test-child-spawn QEMU_TEST_TIMEOUT=300

[Prior tags](tags.log.gz), [joint reservations](joint.log.gz) and
[host regressions](finalhost.log.gz) passed. Main xtask results were
547 passed and 20 ignored. The [extra paired boot](stock-check.log.gz)
ran after verifier changes. It passed functional checks with the same
control image digest but missed direct median rate at 9.44% loss.
Keep it outside the predeclared six-run comparison. The only production
changes are in host validation and reporting. No kernel or service
change was promoted. The full OS gate was not repeated.

The [ordinary child lifecycle boot](ordinary.log.gz) also passed
with the updated verifier and 100 paired serial samples.
