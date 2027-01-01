# Aligned publication of direct and batch records

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Follow-up](scalar-criteria.txt) ·
[Tools](versions) · [Launches](order) · [Second series](scalar/order)

## Decision

Retain the production writer. [Replay](replay.gz) passed all 16
protocol checks. [The screen](screen.gz) exited 2. The first writer
met all six costs on one of three ordinary boots, the scalar writer
on zero of three. Both had longer total lifetimes than at least one
corresponding control. Neither earned a new 30-boot campaign.
[The earlier full campaign](../../dec29/trace-bounded/) remains failed.

[Duplicate injection](duplicate.gz) also exited 2 with duplicate guest
timing series. To reproduce it, copy this directory to a private location,
replace scalar/control1.gz with control1.gz in that copy and run the replay
target with SCHED_WORK pointing to the copy. Both controls used the
same image, so an image check alone would not catch this substitution.

## Question

The [control](control1.asm.gz) uses a load and store per byte on the
direct path. An earlier [word writer](../../dec29/trace-yield-words/)
combined direct copies with child Yield. Here both experimental writers
keep the normal WFE child, fresh scheduling context, status checks,
pool exhaustion, two release stores and single wake. They change only
the contiguous producer and alignment of the two private arrays, with
the same timing instrumentation in the control. No extra notification,
shared buffer, permission or collector change.

The [first writer](trial.patch.gz) exploits a common shape. Both the
19-byte event and the 75-byte decisions line contain a multiple of
four bytes plus three. Write zero to three bytes to align the output,
then four or eighteen words and the remaining suffix. For a nonzero
prefix, combine two consecutive source words by shifting the first
right and the next left. The final source load takes only three
bytes. The zero-prefix branch avoids a shift by 32. Source accesses
use memcpy with no alignment requirement. Wrapping, partial writes,
invalid cursors and loss counting retain the existing path. This
experiment targets little-endian Arm.

In the [first linked requester](trial1.asm.gz) the compiler generated
SIMD shifts with stack transfers around 0x4025dc through 0x402640.
The batch loop calls memcpy at 0x402b18. The [second writer](scalar/trial.patch.gz)
splits the last three-byte load from the full words and requests scalar
registers through empty inline assembly constraints. These constraints
emit no instructions and provide no synchronization.

## Measurements

Each ordinary trial and control boot uses 100 generations on one Arm
virt Cortex-A57 TCG vCPU. Each generation has two direct calls and two
64-call batches in interleaved order. The second column sums setup,
admission, probing and teardown in guest seconds. Post shows median
plain / traced ticks from direct IPC return through validation and
publication at 62.5 MHz. Each remaining pair gives median throughput
loss / p99 growth in percent relative to the same boot's plain arm.
Negative means faster. Limits are strictly below 5 / 10 on unrounded
observations. Both stock restorations omit phase instrumentation.
Silent and stock boots are separate protocol checks.

### First writer

| Boot | Seconds | Post | Direct | Batch | Combined |
|---|---:|---:|---:|---:|---:|
|trial1|11.463|31.0 / 113.0|3.95 / -71.28|-80.89 / -0.29|-158.07 / -41.11|
|control1|15.630|38.5 / 104.0|4.27 / 566.18|-442.18 / 37.57|-401.22 / 38.94|
|control2|13.679|40.0 / 111.0|7.28 / 284|86.48 / 49.99|85.84 / 50|
|trial2|15.932|35.5 / 128.0|-3.99 / -98.38|30.75 / 94.81|84.34 / 34.36|
|trial3|11.530|30.5 / 122.0|8.52 / -0.15|43.11 / 0.18|42.38 / 0.18|
|control3|11.198|29.5 / 102.0|6.72 / 434.49|2.02 / 6.62|-1.63 / 13.41|
|silent|26.578|84.5 / 150.0|0.08 / -77.28|45.74 / -22.79|45.65 / -23.21|
|stock|—|34.0 / 105.5|-0.02 / 1392.94|0.47 / 93.98|0.44 / 94.44|

### Scalar writer

The [second linked requester](scalar/trial1.asm.gz) issues paired
word stores at 0x402628 and 0x402640 and uses scalar shifts. In the
batch, the repeated store at 0x402b14 and final store at 0x402b48
have no per-word memcpy call. A separate 72-byte memcpy remains for
zero prefix at 0x402ba8.

| Boot | Seconds | Post | Direct | Batch | Combined |
|---|---:|---:|---:|---:|---:|
|trial1|16.183|40.5 / 121.0|-0.79 / -96.7|1.33 / 31.7|1.33 / 3.53|
|control1|16.674|43.5 / 112.5|-1.88 / 8.36|79.02 / -17.18|75.38 / -17.18|
|control2|17.014|41.0 / 109.0|7.96 / -17.5|67.66 / -26.1|37.84 / -26.04|
|trial2|16.627|38.5 / 116.5|7.3 / 3013.14|45.12 / -19.38|8.65 / -19.35|
|trial3|16.275|40.0 / 116.0|-2.11 / 3095.48|90.29 / -21.32|90.36 / -21.35|
|control3|16.220|39.5 / 104.5|5.77 / 1635.66|34.61 / 62.86|82.2 / 61.69|
|silent|23.138|87.5 / 149.0|5.08 / 12.85|84.02 / -31.28|89.99 / -3.24|
|stock|—|32.5 / 112.5|-2.48 / 66.44|12.2 / 87.55|12.38 / 101.18|

### Interpretation

Only trial1 in the first series met every cost. The first writer's
traced direct median post-return time exceeded its corresponding
control in all three boots. The scalar change removed the inner call
but its second and third boots already missed direct p99 before any
publication. Traced IPC alone ranked at 2600420 and 2580369 ticks
against full plain p99 of 83551 and 80755. At those observed IPC
durations and plain baselines even removing all post-return work
cannot fix the two tails. The comparison includes any descheduling.
It does not identify its cause or predict the effect of a different
IPC schedule. The large negative values in some cells reflect a
slower plain arm. Do not use them to offset misses.

Both [silent](silent.gz) [boots](scalar/silent.gz) reclaimed generation
50 after waits of 125542179 and 125163686 ticks respectively. Remaining
children completed. Both [clean](stock.gz) [restorations](scalar/stock.gz)
matched the expected stock digest. The [host suite](host.gz) passed
664 focused xtask tests with 146 ignored. The [reader](../../../../xtask/src/qualification/trace_turn.rs)
checks the two series with one shared set of timings. It checks
the four lifetime components in every generation and rejects a changed
generation number or a diagnostic digest substituted into stock.

## Validation and reproduction

[First GCC](gcc.gz) · [Sanitizers](san.gz) · [Scalar GCC](scalar/gcc.gz) ·
[Scalar sanitizers](scalar/san.gz) · [Prior regressions](prior.gz)

The [page oracle](../../../../tests/platform/test_log_ring.c) compares
entire pages, all starting cursors, eight source alignments and every
retained prefix. A separate build forces inlining for path counters.
Each candidate executed the contiguous path 64992 times for direct
and 64096 times for batch records in that build. This counts both
sufficient capacities for each contiguous offset. The uninstrumented
[threaded test](../../../../tests/platform/test_log_handoff.c) checked
4704079 bytes across fragmented reads, loss and 50000 paired writes.
These are host path counts. The linked instructions do not establish
dynamic guest path counts.

    make GUEST_OS=none test-trace-carry test-trace-scalar CC=gcc
    make GUEST_OS=none test-trace-carry test-trace-scalar CC="clang -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
    make GUEST_OS=none qualification-trace-yield-words-replay qualification-trace-frozen-child-replay qualification-trace-bounded-replay
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none qualification-trace-carry-replay
    make GUEST_OS=none qualification-trace-carry-screen

For new boots use a disposable checkout at [base](base) with the
submodules and SDK in versions, set MICROKIT_SDK and SEL4_SDK to the
same SDK, CARGO_NET_OFFLINE=true and TMPDIR=/var/tmp. This checkout
was /var/tmp/cm5-page-d38f7d6af/quarter. Loader debug paths can change
the digest. The reader pins the archived loader and image identities.
Set D to the absolute archive path outside the disposable checkout
and repeat for D pointing at its scalar subdirectory. Execute in the
recorded order. For trial and control set variant to that word.

    gzip -dc "$D/$variant.patch.gz" | git apply -
    /usr/bin/timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-objdump -d _build/qemu_virt_aarch64/child_spawn_parent.elf
    gzip -dc "$D/$variant.patch.gz" | git apply -R -

For silent use silent.patch.gz and test-serial-rx-timeout. For stock
use test-trace-paired on the clean tree. Only one board ran at a time.
Some host validation overlapped on CPUs 16–23. Host scheduling and
guest budget replenishment can both affect observed ticks.
