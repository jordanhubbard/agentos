# Intermediate serial reservation under pressure

[Criteria](criteria.txt) for [#492](https://github.com/jordanhubbard/agentos/issues/492).
The [previous long reservations](../trace-duo/) left 73 of 300 traced
batches at or above 100 ms. Keep the 8/200 ms requester but shorten the
serial reservation to 4/100 ms with 120 extra refills. Keep the 2/50 ms
collector. Nominal shares stay at 4%. This experiment uses 4 KiB more
scheduling context memory than stock across the three roles.

## Results

All [six launches](paired/) passed the 100-generation protocol, including
ordered decisions and the one-second deadline. The separate RX pressure
run passed 41,608 bytes, 1,300 rejections and four TX checkpoints.
The table gives median rate loss and p99 increase in percent against
the plain operations on each boot. Maximum drain uses the guest counter
at 62.5 MHz including descheduling. A pool build on separate CPUs
overlapped part of the series on this shared Linux host.

| Boot | Direct | Batch | Combined | Maximum drain ticks |
|---|---:|---:|---:|---:|
| stock-1 | 15.04 / −95.52 | −86.41 / −0.30 | −84.09 / −0.29 | 21839556 |
| mid-1 | 14.65 / −83.84 | 1.93 / −2.31 | 1.92 / −2.31 | 31223520 |
| mid-2 | 11.69 / 183.12 | 18.38 / 3.68 | 20.77 / 3.93 | 19063976 |
| stock-2 | 1.23 / 0.30 | −38.10 / 2.58 | −36.79 / 1.17 | 4979711 |
| stock-3 | 5.36 / 61.55 | 59.73 / −1.90 | 60.47 / −10.66 | 6073445 |
| mid-3 | 7.30 / 2564.97 | 9.16 / 87.24 | 13.58 / 87.19 | 12049087 |

Only stock-2 met every limit. The candidate had 62 traced batches
at or above 100 ms, including 47 on the first boot alone. All three
missed direct median. In mid-2 and mid-3 traced IPC p99 alone took
49,506 and 348,086 ticks against total plain p99 of 23,241 and 13,065.
Eliminating publication time alone cannot rescue these observed tails.
Keep production unchanged. No 30-boot qualification was triggered.

## Reproduction

Start with da3d97b0 and the [lab setup](../../runbook.md) on Arm virt,
QEMU 10.2.1, Cortex-A57 TCG, release Microkit 2.3.1-agentos-e60776ac-cr2.
Use the [patch](mid.patch.gz) only for mid and RX. Run in table order,
then run RX once. PROOF points at this directory.

    gzip -dc "$PROOF/mid.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

On the retained branch run `make qualification-trace-mid-replay`.
The reader checks pinned loader and OS digests, schedule, flags,
priorities, fresh samples and recomputed costs. It rejects conflicting
refills, period, budget and priority records. See the
[replay](replay-mid.log.gz) and [host checks](host.log.gz).
