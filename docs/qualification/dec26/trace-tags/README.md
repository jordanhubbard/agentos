# Caching serial producer labels under paired load

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Experiment](tag.patch.gz) · [Boots](paired/) ·
[Replay](replay.log.gz)

## Decision

Keep the production collector unchanged. Both builds passed the functional
checks on all three boots. Only one boot per build passed all cost checks.
No 30-boot campaign was justified for this variant.

The experiment caches a trusted producer's formatted label in private
per-ring state after the first short prefix. It copies a fixed 48 bytes
to the transfer slot, writing the payload at the exact end of the prefix.
Only the original prefix, payload and newline are submitted. Each record
still needs one synchronous WRITE and a validated acknowledgement.
The cache is cleared at registration. Fragments and loss reporting retain
the private slow path. No shared cursor, producer input or caller-selected
virtual port supplies a cache key. Both builds include the
[PL011 correction](../serial-labels/).

## Measurements

Rows follow launch order. Each cell gives percent median rate loss /
p99 increase for 100 generations. Negative means faster in that sample.
Require strictly below 5 / 10 in every column. Both modes retain the
same 62.5 MHz clock and deadline, including time off CPU.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 6.50 / -85.56 | 48.34 / -0.18 | 42.21 / 0.69 |
| tag-1 | 3.19 / -62.71 | -53.44 / 2.69 | -51.59 / 3.33 |
| tag-2 | 2.09 / 40.96 | 3.03 / 0.44 | 3.16 / 0.14 |
| stock-2 | 3.11 / -48.10 | -217.82 / -2.53 | -218.24 / -2.62 |
| stock-3 | -0.08 / 4307.05 | 2.52 / 3.66 | 4.75 / 4.04 |
| tag-3 | 5.60 / 856.45 | 5.61 / 3.81 | 5.71 / 63.67 |

In tag-2 and tag-3 the traced direct p99 through STATUS return alone
was 99,769 and 1,933,787 ticks respectively. Both exceed 110% of the
corresponding full plain p99 of 70,849 and 202,755. Even eliminating
all post-return cost with those IPC samples fixed would miss. This
does not predict a new schedule or establish physical performance.

## Reproduction

Use [the Arm lab](../trace-tune/README.md#reproduction) with QEMU 10.2.1,
one Cortex-A57, release MCS, Clang 23.0.0git and two disposable copies.
The builds started at 7975cd45 with the driver, contract and host tests
from bb5471c0. The later log-ring fixture is outside the paired image.
The host i9-14900KF was shared with the gate. Use PROOF for this directory.
Apply only in the candidate copy, then run each boot in the order above.

    gzip -dc "$PROOF/tag.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

Both [GCC](tag-gcc.log.gz) and [Clang](tag-clang.log.gz) sanitizer runs
passed the [same host checks](../serial-labels/). Replay on the evidence
checkout rechecks the pinned digests, protocol and reported costs. It
[rejects swapped triplets](swap.log.gz) and the [prior replay](prior.log.gz)
still passes. Replay success includes cost misses.

    make qualification-trace-tags-replay qualification-trace-scan-replay
