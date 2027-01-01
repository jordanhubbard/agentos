# Aligned stores and the remaining time after STATUS

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base and tools](versions) · [Order](order.txt) ·
[Paired captures](paired/)

Keep the stock writer. Only words-1 met all six limits, so the
candidate did not advance to 30 fresh boots. All six pilots and
the separate RX pressure boot passed the functional checks, including
100 generations per boot, denied requests, ordered decisions, the
stalled collector with 32 lost writes, recovery and one-second
deadlines. [Restored stock](restore.gz) passed again and matched the
original image digest.

## Results

Each cell gives median rate loss / p99 growth in percent. Both must
be strictly below 5 / 10. Negative values mean improvement. These
are guest ticks at 62.5 MHz on shared-host Arm virt QEMU TCG. Host
contention and sporadic scheduling affect the measurements.

| Boot | Direct | Batch | Combined | Max drain ms |
|---|---:|---:|---:|---:|
| stock-1 | −13.07 / 8.87 | 51.02 / 24.32 | 51.06 / 24.30 | 445.47 |
| words-1 | 2.02 / 6.06 | 1.96 / −1.01 | 1.95 / −0.94 | 398.88 |
| words-2 | −0.38 / 954.21 | 0.32 / −38.73 | 0.34 / −38.68 | 440.56 |
| stock-2 | 3.32 / 74.18 | 1.47 / 93.58 | 1.62 / 93.59 | 149.30 |
| stock-3 | 5.93 / −10.01 | 1.11 / −36.30 | 2.74 / −36.32 | 299.62 |
| words-3 | 7.77 / −25.84 | 3.70 / 27.46 | 3.91 / 27.40 | 350.71 |
| RX | −3.78 / −49.66 | 10.54 / −50.42 | 7.16 / −49.40 | 302.95 |

[Replay](replay.gz) places words-2 generations 38 and 48 over the
latency limit by IPC return. The plain p99 was 217316 ticks. The
traced p99 reached 2290960 ticks. On words-3 the rate limit failed
after return. Changing publication can affect the schedule on future
runs. Neither observation isolates a kernel cost.

## What changed

The [trial patch](candidate.patch.gz) uses a 0–3 byte prefix to align
four words in a 19-byte contiguous record. It loads fixed source
offsets and shifts in registers on little-endian targets. It retains
the original wrap and partial paths, loss accounting, release store
and shared wake after the 64-decision batch. The measured parent
object grew by 148 text bytes. Compare [stock](stock.asm.txt) and
[trial](words.asm.txt) excerpts from the actual builds, labeled
stock.o and real.o in [object sizes and hashes](objects.txt).
A preliminary scratch compile with an override include directory
produced a different object and was excluded from the comparison.

The retained [host tests](../../../../tests/platform/test_log_ring.c)
exercise all eight source offsets against all 4080 cursors, five
space limits and literal lengths 19, 32 and 75. Sources end at the
allocation boundary. [Clang and GCC](bounds.gz) passed address and
undefined-behavior sanitizers for both implementations.

The [new analysis](../../../../xtask/src/qualification/trace_post.rs)
reports the maximum constant post-return cost compatible with each
direct limit. Hold the measured traced IPC samples fixed. Let B and I
be sums of the two middle plain and IPC observations respectively.
Let P and Q be the corresponding 99th order statistics. Adding t ticks
to each traced IPC preserves ranks. The strict inequalities are
19(I + 2t) < 20B and 10(Q + t) < 11P. The report uses integer floors
after subtracting one from each numerator. Negative values mean even
zero ticks fail. Observed median post-return times are split by
traced-first and traced-second order. These descriptive medians
cannot substitute for sorting complete calls.

| Archived series | Boots | Negative rate limit | Negative latency limit | Either |
|---|---:|---:|---:|---:|
| [Shared call](call.json) | 30 | 7 | 1 | 8 |
| [Shared call and in-place batch](span-call.json) | 30 | 9 | 8 | 15 |

These are [replays](series-final.gz). Both original M3 failures stand.
The [first replay](series.gz) caught accidental duplication of the
new field in images.json. The corrected reader emits a separate
direct-budget.json and compares the existing reports unchanged.
[56 earlier checks](history-final.gz), [host and policy](host.gz)
and [xtask](rust.gz) passed. The Rust library suite passed 640 tests
with 89 ignored. No hardware test, full OS gate or assurance claim.

## Reproduction

From the checkout root with cached Cargo dependencies run the following.

```sh
data=docs/qualification/dec28/trace-words
make GUEST_OS=none qualification-trace-words-replay
make GUEST_OS=none qualification-trace-call-series-replay qualification-trace-span-call-series-replay
make -k GUEST_OS=none $(cat "$data/targets.txt")
cargo test --offline -p xtask
make test-host
make GUEST_OS=none policy-check
cargo fmt -p xtask -- --check
```

For fresh timings use an initialized disposable checkout, the listed
release SDK in MICROKIT_SDK and SEL4_SDK, and suitable CPU affinity.
The archived sources and boot identities are pinned for replay.
Fresh observations vary.

```sh
set -eu
data=docs/qualification/dec28/trace-words
w=$(mktemp -d)
gzip -dc "$data/candidate.patch.gz" > "$w/candidate.patch"
for n in stock-1 words-1 words-2 stock-2 stock-3 words-3 rx; do
  target=test-trace-paired
  case "$n" in
    words-1|words-3) git apply "$w/candidate.patch" ;;
    stock-2) git apply -R "$w/candidate.patch" ;;
    rx) target=test-serial-rx-pressure ;;
  esac
  timeout -k 15 500 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$w/$n.log" 2>&1
  sha256sum _build/qemu_virt_aarch64/agentos.img
done
git apply -R "$w/candidate.patch"
make test-trace-paired QEMU_TEST_TIMEOUT=300
```

For both header versions repeat the following in the disposable checkout.

```sh
for cc in clang gcc; do
  "$cc" -std=c11 -Wall -Wextra -Werror -O2 -fsanitize=address,undefined -fno-sanitize-recover=all -Iplatform/include tests/platform/test_log_ring.c -o "$w/test-$cc"
  "$w/test-$cc"
done
```
