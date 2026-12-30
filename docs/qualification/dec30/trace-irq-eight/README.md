# Serial IRQ binding and requester refill capacity

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Original criteria](criteria.txt) · [UTC order](order) · [Tools](versions)

## What ran

AArch64 QEMU, one boot at a time. Each arm uses identical lifetime
markers, fresh children and full eight-word STATUS calls. The parent,
serial and collector each retain 2 ms per 50 ms with priorities
150/225/235 and zero flags. The number in the arm name is the parent's
extra refill count. Serial and collector keep 56. The earlier
[retry study](../../dec28/trace-kernel-clock/) motivated testing eight
entries alongside the [IRQ experiment](../../dec29/trace-irq-turn/).

**Deviation from criteria.** Both IRQ patches bind the active serial
scheduling context to its sole interrupt notification during root setup,
before pd_tcb_start. The proposed after-startup transition was never
exercised. See [the combined patch](irq8.patch.gz) at the notification
binding in main.c. The records establish configuration and observed
latencies. They cannot identify which budget paid for each call or
establish safety under adversarial clients or interrupt load.

## Reproduction

For archive checks on this branch run

```sh
make GUEST_OS=none qualification-trace-irq-eight-replay
make GUEST_OS=none qualification-trace-irq-eight-screen
```

To collect fresh samples use a separate clean clone at [base](base)
with initialized submodules and the SDK and toolchain in [versions](versions).
Set D to the absolute path of this archive. For each entry in [order](order)
use its arm name without the round suffix. Skip both patch commands for stock.
Preserve combined stdout and stderr and the Make exit status before reversing
the patch, including on failure.

```sh
gzip -dc "$D/$arm.patch.gz" | git apply -
timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
gzip -dc "$D/$arm.patch.gz" | git apply -R -
git diff --exit-code
```

The Rust reader pins the images, exit codes and launcher outcomes.
It checks the schedule, protocol, 100 unique generation positions per
boot, timing correlation and cross-capture uniqueness. Negative controls
challenge the IRQ and refill choices, refusal reason, host summaries,
generation order and substitution of diagnostic images into stock.
The nine changed schedules must retain the exact refill refusal and
only a direct host timing report. Batch and combined costs for those
runs are reconstructed from the guest rows. Stock restoration is
checked separately. A replay pass only validates this evidence.

## Results

[Replay](replay.gz) passed. [The screen](screen.gz) exited 2.
All three active56 controls and restored stock passed the protocol.
All nine altered launches failed with the required refill refusal.
No changed schedule cleared both costs and lifetime even once. The
two cost-only passes (irq56-1 and irq8-3) took 0.629 and 0.165 s
longer than their respective controls. Active8 shortened the first
two lifetimes but missed batch or combined costs on all three.
Control lifetimes themselves varied by over five seconds. These
uncontrolled host conditions and three repetitions cannot isolate a
causal scheduling effect. Retain the stock configuration and the
[failed 30-boot result](../../dec29/trace-bounded/).

Each pair below gives median rate loss and p99 latency increase in
percent. Negative values indicate improvement. Strict limits are
below 5 and 10 respectively, before rounding. Seconds sum setup,
admission, probes and teardown over 100 generations at 62.5 MHz.

| Arm and round | Seconds | Direct | Batch | Combined |
|---|---:|---:|---:|---:|
| active56-1 | 16.243 | 3.71 / 0.09 | 76.65 / -21.47 | 42.92 / -21.48 |
| active8-1 | 14.473 | -0.99 / -34.05 | -46.47 / 63.04 | -39.99 / 62.91 |
| irq56-1 | 16.872 | 2.91 / -72.27 | -2.54 / -2.38 | -2.44 / -2.41 |
| irq8-1 | 16.718 | 4.76 / 22.25 | 1.26 / 0.43 | 1.25 / 0.42 |
| active56-2 | 10.845 | 4.44 / 5.56 | 9.94 / 3.44 | 13.34 / 3.45 |
| active8-2 | 9.559 | -0.09 / 103.99 | 26.79 / 2.89 | 30.63 / 2.85 |
| irq56-2 | 17.925 | 10.55 / -58.57 | 5.45 / 24.67 | 3.72 / 24.02 |
| irq8-2 | 11.014 | 3.66 / -78.98 | -0.79 / 0.66 | -2.23 / 43.13 |
| active56-3 | 11.348 | -1.09 / -26.86 | 43.46 / 0.04 | 43.53 / -0.13 |
| active8-3 | 14.641 | -0.47 / -87.49 | 79.92 / 34.72 | 80.24 / 34.15 |
| irq56-3 | 12.272 | 8.27 / 3.74 | 4.34 / 49.05 | 0.45 / 49.06 |
| irq8-3 | 11.513 | -2.02 / -80.09 | 0.73 / 3.57 | 0.57 / 0.08 |

[Host checks](host-final.gz) passed with 664 xtask library tests,
147 ignored. [Regressions](regression-final.gz) passed. Initial host
and regression logs precede the stricter host timing check. Reproduce
the final runs with

```sh
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none qualification-trace-irq-turn-replay qualification-trace-carry-replay qualification-trace-bounded-replay test-trace-yield-words qualification-trace-yield-words-replay
```

Only the host evidence reader, Make targets and diagnostic archive
change. No new target behavior, physical acceptance, full OS gate
or release qualification is claimed.
