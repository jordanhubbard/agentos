# Crossing serial replenishment and direct trace size

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Versions](versions.txt) · [Launch order](order.txt)

The [49 ms serial period](../../dec24/trace-periods/) previously passed
batch and combined costs on three boots. [Short records](../trace-short-direct/)
later passed direct throughput on three boots with the original schedule.
This experiment runs both on the same base, separately and together.

| Image | Direct bytes | Serial budget and period |
|---|---:|---:|
| stock | 19 | 2000 µs / 50 ms |
| short | 5 | 2000 µs / 50 ms |
| window | 19 | 1960 µs / 49 ms |
| both | 5 | 1960 µs / 49 ms |

Every role retains 4% with 56 extra refills. Requester and collector
remain at 2000 µs per 50 ms. The root reports the period only after
checking the configured parameters and successful bindings. Each
traced generation uses a single wake covering the direct publication
and the 64 ordered decisions. The collector expands the five-byte
form for the configured parent. Short records can increase output
per ring. All variants keep the deadline, serial output, loss,
authority, stall and recovery checks. The trial patches remain private
to the lab. Guest elapsed time includes preemption and host effects.

## Reading the replay

The [reader](../../../../xtask/src/qualification/trace_release.rs)
still tests the plain and traced halves of each boot against one
another. Each STOCK_COMPARISON additionally compares one candidate
boot's plain and traced times separately with one unmodified boot's
plain times. All nine candidate boots are compared with all three
controls. This exposes baseline changes without choosing a favorable
control. No cross-boot result contributes to the verdict. The host is
shared and the comparisons cannot attribute a change to the code.

COMBINED_CROSSINGS lists every traced generation at or above 110%
of that boot's plain p99 for sums. With 100 samples, two crossings
mean a miss. The reader first adds elapsed times within each generation
and then ranks the sums. It reports whether the batch by itself
exceeds that same combined threshold and whether removing every
direct tick after STATUS return would still leave a crossing at
the observed timings. It does not model a rescheduled workload.

On both-2 the plain combined p99 was 15,119,877 ticks. Generations
1 and 67 crossed. Generation 67 combined 2,734,221 direct ticks and
15,682,756 batch ticks. Each was within its respective limit. Their
sum reached 18,416,977 ticks. Only 325 of those ticks elapsed after
STATUS return in the direct operation. On both-1 the traced direct
p99 already included 2,957,006 ticks through return against a plain
total p99 of 70,353 ticks.

## Results

Each cell gives median rate loss / p99 latency increase in percent.
Negative values mean faster traced measurements. Strict limits are
5% and 10%. Drain times are 62.5 MHz guest ticks.

| Boot | Direct | Batch | Combined | Maximum drain |
|---|---:|---:|---:|---:|
| stock-1 | 0.07 / -4.22 | 2.64 / 1.00 | 2.94 / 0.93 | 28111339 |
| short-1 | 2.97 / -4.97 | -3.99 / 2.41 | -3.98 / 2.39 | 22084163 |
| window-1 | -17.57 / 7.97 | 2.72 / 1.74 | 3.25 / 1.51 | 31601304 |
| both-1 | 3.39 / 4103.47 | 0.36 / 3.00 | 0.28 / 20.76 | 24990181 |
| both-2 | -49.73 / 0.58 | 3.41 / 5.15 | 3.55 / 21.81 | 27983044 |
| window-2 | 33.42 / 2.56 | -31.81 / 39.69 | -31.48 / 16.89 | 34905192 |
| short-2 | 0.84 / 281.94 | -4.48 / 127.14 | -3.20 / 127.53 | 24473119 |
| stock-2 | 3.74 / 2159.53 | 47.41 / -15.18 | 47.68 / -15.18 | 25059552 |
| window-3 | -1.04 / -0.36 | 2.45 / 19.16 | 2.94 / 19.16 | 28022402 |
| stock-3 | 7.48 / 7.69 | 47.69 / 25.26 | 47.63 / 25.20 | 28087579 |
| both-3 | -37.21 / 10.32 | 3.72 / -16.85 | 5.40 / -17.00 | 27989491 |
| short-3 | -13.10 / 3.45 | 1.82 / 20.10 | 1.82 / 20.29 | 25233960 |

All 1,200 generations in the [paired boots](paired/) passed protocol
and deadline checks. The longest drain took 558.5 ms. All three
combined candidates passed batch costs. None passed all costs,
including when compared separately against each stock control.
Only short-1 met all costs against all three external controls.
No design met the precondition for a new 30-boot campaign.
Keep the original schedule and record format.

The [independent RX run](paired/rx.log.gz) on the combined variant
verified 41,608 bytes, 1,300 rejections and four TX checkpoints.
[Replay](replay.log.gz) checks the pinned loader and image hashes
and rejects switched schedules. The [ten earlier replay targets](regression.log.gz)
covered 60 archived paired boots. In all 24 combined p99 misses
among those boots, the batch alone crossed the combined threshold
at least twice. Generation 67 on both-2 illustrates a different
case. No claim of causality follows from the comparisons.

## Reproduction

Use the [lab setup](../../runbook.md) on f48dda1f and set PROOF
to the absolute path of this directory. Apply [short](short.patch.gz)
for short or both, [window](window.patch.gz) for window or both,
and neither for stock. Reverse each applied patch with git apply -R
before the next run. Use [launch order](order.txt), one QEMU at a
time. Some host tests ran on CPUs 16–23 during the campaign.

    gzip -dc "$PROOF/short.patch.gz" | git apply
    gzip -dc "$PROOF/window.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

For rx apply both and substitute test-serial-rx-pressure. With both
patches applied the [GCC](gcc.log.gz) and [Clang](clang.log.gz)
ring tests passed under undefined behavior instrumentation.

    for cc in gcc clang
    do
        make test-log-ring-host GUEST_OS=none CC="$cc -DAGENTOS_TRACE_PAIRED -fsanitize=undefined -fno-sanitize-recover=all"
    done

On the retained branch without the patches, run the following with
the [pinned SDL build](../cm5-join/remoteos-sdl.digest) in REMOTEOS_SDL_BIN.

    make GUEST_OS=none qualification-trace-window-replay
    make GUEST_OS=none qualification-trace-{split,short-direct,quick,sporadic-irq,encoded,mid,fixed,duo,joint,blend}-replay
    cargo test --locked --offline -p xtask --lib
    make test-host

The [Rust suite](full.log.gz) passed 554 tests with 34 ignored.
The capture targets above run separately. See the [host log](host.log.gz).
