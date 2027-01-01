# Aligned 16-byte window inside the direct record

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Lab revision](base) ·
[Reader parent](reader) · [Toolchain](versions)

The [previous trial](../trace-offset/) had only eight ticks of
uniform post-return budget in one direct median miss. Test whether
using two 64-bit source loads instead of 19 byte loads can reduce
the elapsed post-return interval with stock reservations. The earlier
[carry trial](../../dec30/trace-carry/) also changed batch writes.

## Implementation

The [private patch](trial.patch.gz) aligns the event source to eight
bytes and specializes only complete, contiguous constant-length
19-byte records on little-endian builds. It reads 8 + 8 + 3 bytes by
memcpy. For prefix p = (−head) mod 4, extract 16 bytes starting at p.
The shift is performed only for p in 1..3, so neither shift reaches
64. The destination is four-byte aligned. For i in 0..2, copy byte i
if i < p, otherwise byte 16+i. This covers exactly the three bytes
outside the aligned window. No padding, access before the ring head,
or modification to another record. The old partial and wrapping path,
loss accounting and release store remain. No work moves outside the
measured interval. This changes a shared header and could affect
other compiled callers.

The [linked requester](lanes-1.asm.gz) shifts at 0x4021e4, issues two
pairs of 32-bit stores at 0x40225c and 0x402264, writes three edge
bytes and publishes at 0x40229c. Compare [stock](stock-1.asm.gz).
Static inspection cannot establish invocation counts.

[Clang](clang.gz), [GCC](gcc.gz) and [Clang ASan/UBSan](sanitized.gz)
compared every source alignment modulo eight, every ring offset and
all partial lengths at -O2, including wrap and concurrent handoff.
A separate forced-inline build counted 64992 direct copies. These
tests check the patch in an isolated header directory.

## Reproduction

Follow the [Arm lab setup](../trace-asymmetric/#reproduction) with
the recorded lab commit. Apply trial.patch.gz with git apply only
for lanes and rx, reversing the patch before the next build. Run
the [recorded order](order). Use llvm-objdump -d on
_build/qemu_virt_aarch64/child_spawn_parent.elf for each first boot.
In this checkout unset SCHED_WORK to replay the archive or set it
to the parent of paired/ for new captures.

```sh
make GUEST_OS=none test-trace-lanes CC=clang
make GUEST_OS=none test-trace-lanes CC=gcc
make GUEST_OS=none test-trace-lanes CC="clang -fsanitize=address,undefined -fno-sanitize-recover=all"
make GUEST_OS=none qualification-trace-lanes-replay
make GUEST_OS=none qualification-trace-lanes-screen
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Results

Arm virt TCG with one vCPU, 62.5 MHz guest ticks including scheduling
and host delays. Same pressure, alternating order and active 2 ms per
50 ms reservations as stock. Each boot covers 100 generations, one
direct and 64 batch STATUS calls per arm. Require strict <5% median
rate loss and <10% p99 increase for every scope before rounding.
Negative values favor tracing. Post is the median elapsed time between
traced direct IPC return and end, including validation. Max drain is
measured from traced direct start.

| Boot | Direct loss / p99 % | Batch % | Combined % | Post ticks | Max drain ms |
|---|---:|---:|---:|---:|---:|
| stock-1 | 7.35 / 12.84 | −3.46 / 43.37 | −3.91 / 53.49 | 95 | 201.57 |
| stock-2 | 2.75 / −3.24 | 3.20 / 34.95 | 3.29 / 34.90 | 102.5 | 251.90 |
| stock-3 | 1.21 / 1759.48 | −2.15 / 20.37 | −1.69 / 21.02 | 100 | 445.07 |
| lanes-1 | −1.17 / 1.60 | 7.67 / 21.41 | 7.08 / 21.29 | 87 | 350.37 |
| lanes-2 | 2.70 / 183.56 | 76.22 / 29.04 | 74.64 / 29.09 | 86.5 | 350.14 |
| lanes-3 | 1.68 / 4.01 | −1.04 / 26.20 | −0.80 / 26.07 | 85.5 | 348.69 |

All three candidate post medians were lower than every stock post
median. All six boots missed batch p99. In lanes-2, traced IPC p99
alone was 105167 ticks versus a complete plain direct p99 of 37211.
Its batch medians were 655776.5 plain and 2757339.5 traced ticks.
The measured shift in post medians cannot establish that the copy
itself caused a change to the entire protocol. Retain stock.

## Qualification boundary

[Before the fix](before.gz), the ordinary paired boot reader accepted
five private success images with stock scheduling records, including
the writer trial and four STATUS implementations. This demonstrates
single-boot admission only. It does not establish that a full 30-boot
campaign passed. [The fix](guard.gz) rejects these images before
measurement. [The expanded regression](all-guards.gz) checks 16 distinct
archived success, RX and deliberate fault binaries against the same
exclusion, including the original failure return codes. This covers
known digests. Local logs and hash files cannot authenticate themselves.

All eight [QEMU launches](paired/) returned zero including RX overflow
recovery and stock restoration. [Replay](replay.gz) passed and the
[screen](screen.gz) returned Make status 2 with zero of three boots
meeting every cost in either group. No new 30-boot campaign, promoted
OS change, full OS gate or physical measurement.

[Host checks](host.gz) passed with 687 focused tests and 176 ignored.
The [seven dedicated replays](regress.gz) passed with the exclusions
in place. Run the following in Bash.

```sh
cargo test --locked --offline -p xtask --lib stock_schedule_does_not_authorize_private_code -- --nocapture
make GUEST_OS=none qualification-trace-{repeat-status,status-chain,status-frame,status-scalar,offset,carry,yield-words}-replay
```

[Reused stock](stale.gz) failed on a duplicate guest timing series.
To reproduce, copy paired/ to a temporary SCHED_WORK, replace the
stock-2 triplet there with ../trace-offset/paired/stock-2.* and run
the lanes replay.
