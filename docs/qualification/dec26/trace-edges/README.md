# Aligned Arm event copies and the limits of publication savings

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Paired captures](paired/) · [Replay](replay.log.gz)

## Decision

Keep production unchanged. All six QEMU boots completed 100 paired
generations each with the original service, ordering and deadline
checks. All six missed batch p99. No candidate qualified for the
30-boot campaign. The table follows launch order. Each cost cell is
median rate loss / p99 increase in percent. Negative values indicate
improvement. The strict limits remain below 5 / 10. The last column
shows the minimum direct-only cut defined below.

| Boot | Direct | Batch | Combined | Direct ticks |
|---|---:|---:|---:|---:|
| stock-1 | 2.33 / 3.33 | -1.15 / 25.68 | 0.33 / 25.14 | 0 |
| edge-1 | 6.18 / 6787.90 | 11.39 / 155.61 | 11.86 / 155.34 | null |
| edge-2 | 5.67 / -94.97 | -2.66 / 62.28 | -2.72 / 59.85 | 24 |
| stock-2 | -4.96 / 6628.68 | -1.48 / 21.24 | -1.49 / 21.07 | null |
| stock-3 | -44.22 / 0.59 | 2.23 / 24.73 | 3.31 / 24.67 | 0 |
| edge-3 | 8.47 / -93.92 | 46.85 / 26.26 | 46.77 / 26.23 | 1187 |

On edge-1, traced direct p99 was 2526550 ticks at generation 56.
Of those, 2526350 elapsed through STATUS return and 200 afterwards.
Plain p99 was 36681 ticks. Stock-2 also had a large direct p99
increase. IPC timing in this fixture includes descheduling, so this
does not identify the service itself as the cause. On edge-2 and
edge-3 the direct model with matching IPC durations falls inside
both limits, but removing direct post-return work cannot fix their
batch misses. The next useful experiment should address scheduling
during the batch and measure the path through IPC return.

## What a publisher change can affect

The [pilot reader](../../../../xtask/src/qualification/trace_release.rs)
now reports a SENSITIVITY row per launch with direct IPC measurements.
The ordinary PILOT row and acceptance gates still use the actual guest
durations. All three calculations retain generation order until the
durations are assembled. No new guest timestamps are needed.

* direct_without_post compares the full plain request with only the
  measured traced interval through STATUS return. This removes even
  the subsequent result checks. It is an optimistic bound for shortening
  direct publication while keeping the IPC and scheduling samples fixed.
* direct_with_plain_ipc replaces each traced IPC duration with that
  generation's plain IPC duration while retaining the measured traced
  post-return work. This separates the observed differences arithmetically.
  The two calls can have different scheduling and cache histories.
* required_post_savings uses the [existing minimum-savings calculation](../../../../xtask/src/qualification/trace_post.rs).
  For a fixed cut in ticks it shortens each traced direct observation
  by at most that amount, stopping at the observed IPC return. It adds
  the original batch durations by generation for combined measurements.
  Zero means the gate already passed. Null means even the optimistic
  bound misses it. Batch durations are unchanged.

### Historical replay

[Five previous archives](prior.log.gz) supplied 33 pilot records, in
pack, blocks, tune, reset and release order. In 14 records the direct
gate alone was unreachable with free post-return work. In 21 the batch
failed. These sets overlap. Across all three scopes 27 were unreachable,
five were already passing and only reset's lazy-1 had a positive feasible
cut, 1355 ticks. These counts describe archived samples from different
experiments, with no independence or aggregate qualification claim.
They argue against more direct-only copy variants as the main strategy.

## What changed in the private build

The [patch](edge.patch.gz) aligns the 19-byte event source to four bytes.
When the whole event fits contiguously, the writer splits three edge bytes
around a 16-byte aligned body. A nonzero prefix uses shifts to align the
remaining bytes. All accesses remain within the exact source and
destination spans. Other alignments of the source, wrapping, partial
appends, release publication and loss handling retain the existing path.

The [stock requester](stock-1.asm.gz) uses 19 byte loads and stores
at 0x40221c through 0x4022c0. The [candidate](edge-1.asm.gz) uses
vector shifts, a stack spill and word stores at 0x402200 through
0x402234 for nonzero prefixes. With an aligned destination it uses
lane and paired stores near 0x40228c. Static disassembly cannot show
dynamic frequency. Both [flat loaders](loader-flat.sha256) match.

## Reproduce

Use separate disposable Git copies in the [same Arm lab](../trace-tune/README.md#reproduction).
The stock lab reproduced the previous image digest. Only log_ring.h and
parent_pd.c differed between the two source trees. Set PROOF to this
directory in the evidence checkout. In the candidate copy run

    gzip -dc "$PROOF/edge.patch.gz" | git apply
    work=$(mktemp -d)
    for cc in gcc clang; do
        "$cc" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
          -Iplatform/include "$PROOF/check.c" -o "$work/check-$cc"
        "$work/check-$cc"
    done
    make test-log-ring-host

[GCC](gcc.txt) and [Clang](clang.txt) each passed 1713600 [whole-page
comparisons](check.c), covering 21 lengths, four source offsets, 4080
heads and five capacity cases. [Ring regression](ring.log.gz) passed.
Run each boot in its corresponding copy with

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-objdump -d --no-show-raw-insn _build/qemu_virt_aarch64/child_spawn_parent.elf

In the checkout with the evidence and the [external SDL build](../cm5-join/README.md#host-regression-with-the-external-display-service) run

    make qualification-trace-edges-replay
    make qualification-trace-pack-replay qualification-trace-blocks-replay qualification-trace-tune-replay qualification-trace-reset-replay qualification-trace-release-replay
    make test-host REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

The [host run](host.log.gz) passed 544 xtask tests with 16 ignored and
32 live SDL checks. The six dedicated archive replays use explicit
ignored-test selection. Host tests overlapped part of the QEMU work.
