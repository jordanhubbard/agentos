# Serial trace timing reuse and separate probe functions

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Tools and topology](versions.txt)

## Timing evidence

The [old reader](before.log.gz) accepted a second copy of a real
paired capture after changing just the first plain batch by one tick.
The [series reader](../../../../xtask/src/qualification/trace_series.rs)
now rejects an exact match on any of the four ordered 100-sample
columns from an earlier accepted boot, including a column moved
between arms. [Reproduction after the change](after.log.gz) checks
that the two records pass separately and that rejecting the second
leaves the first intact. This detects accidental reuse. A dishonest
operator could edit all four columns. Coincidental full matches require
fresh evidence.

The [pilot reader](../../../../xtask/src/qualification/trace_release.rs)
also reports PLAIN_REPEAT. The first ID is the measured stock boot,
the second is the reference stock boot. Each comparison uses only
untraced samples within one image triplet. Both directions matter
because the denominators change. This report has no effect on the
within-boot verdict.

The [11 earlier screens](regression.log.gz) passed replay with 72
captures including 33 distinct stock log digests. For each stock
triplet there are six ordered comparisons. Out of 66, direct passed
both thresholds 33 times, batch 33 and combined 31. Only 20 passed
all six thresholds. Comparisons reuse the same observations. These
are descriptive counts. They cannot identify where delays originated
or establish production overhead.

## Probe layout

The [trial patch](outline.patch.gz) moves the direct and batch probe
functions out of run_generation and aligns them to 64 bytes.
The stock object has a single 13,716-byte run_generation function.
The trial object has 4,608 bytes in run_generation, 4,744 bytes in
peer_probe and 4,904 bytes in batch_probe. The [symbol sizes](sizes)
come from llvm-nm on the Arm requester object in [launch order](order.txt).
These sizes exclude padding and other functions. Both arms use the
same full-frame serial IPC and the 62.5 MHz guest counter.

## Results

[Recorded boots](paired/) and [recomputed costs](replay.log.gz)
give median rate loss / p99 increase as percentages. The limits
are strictly below 5 / 10 respectively. Negative values indicate an
improvement. All 600 paired generations completed within the one-second
deadline. Maximum drain was 31,086,355 ticks (497.4 ms).

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 6.00 / 3164.42 | -0.20 / -0.12 | 0.29 / 0.01 |
| outline-1 | 1.46 / -95.19 | 1.55 / 28.63 | 1.59 / 28.65 |
| outline-2 | -0.72 / 8758.50 | 2.63 / 49.80 | 3.45 / 49.73 |
| stock-2 | 0.60 / 72.18 | 9.75 / -43.79 | 11.86 / -43.77 |
| stock-3 | -13.89 / -0.91 | 0.72 / 22.24 | -0.24 / 24.79 |
| outline-3 | -10.52 / 4.79 | 0.73 / 0.30 | 0.95 / 0.20 |

Only outline-3 met all costs. On outline-2, six traced direct calls
had crossed the p99 threshold by STATUS return, before publication.
The plain p99 was 32,512 ticks. Just one of the six comparisons
between plain stock runs passed all limits. The separate
[RX pressure boot](paired/rx.log.gz) verified 41,608 bytes, 1,300
rejections and four transmit checkpoints. Keep the original layout.
The trial did not meet the prerequisite for the 30-boot campaign.

## Reproduction

Use the [lab setup](../../runbook.md) at 8037b96c and set PROOF to
this directory's absolute path. Use one QEMU Arm virt Cortex-A57 at a
time in the recorded order. Apply the patch before outline-1 and
outline-3. Reverse it before stock-2 and after RX. For RX use
test-serial-rx-pressure in place of test-trace-paired. Host tests and
compilation on CPUs 16–23 overlapped some boots. This shared Linux
host provides no exclusive core or physical latency guarantee.

    gzip -dc "$PROOF/outline.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-nm -S --size-sort _build/qemu_virt_aarch64/child_spawn_parent.o
    gzip -dc "$PROOF/outline.patch.gz" | git apply -R

On the retained branch with the [pinned operator](../cm5-join/remoteos-sdl.digest)
in REMOTEOS_SDL_BIN, run the following in Bash.

    make GUEST_OS=none qualification-trace-outline-replay
    make GUEST_OS=none qualification-trace-{window,split,short-direct,quick,sporadic-irq,encoded,mid,fixed,duo,joint,blend}-replay
    cargo test --locked --offline -p xtask --lib
    make test-host

The [Rust suite](full.log.gz) passed 556 tests with 35 ignored.
Capture replays run separately. See the [host suite](host.log.gz).
