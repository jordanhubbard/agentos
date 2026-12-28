# Compact STATUS return under pressure

For [#492](https://github.com/jordanhubbard/agentos/issues/492), keep
stock. The [trial](compact.patch.gz) shares one out-of-line STATUS call
and returns opcode, length, result and baud in two registers after full
frame validation. It preserves the caller checks and timed interval.
[Object sizes](sizes) show run_generation shrinking by 452 bytes with
316 bytes added for [timed_status](timed_status.asm).

All six single-vCPU Arm virt Cortex-A57 TCG boots passed 100 generations
each, with 64 ordered outcomes per batch. The seventh boot passed
[RX pressure](paired/rx.log.gz), including stall recovery and revocation.
The [criteria](criteria.txt) require rate loss below 5% and p99 increase
below 10% in every scope on every candidate boot. Only stock-2 passed
all six limits. No 30-boot campaign followed.

Each cell gives median rate loss / p99 latency increase in percent,
traced versus plain within the same boot. Negative means improvement.
See [replay](replay.gz), [order](order.txt) and [captures](paired/).

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 5.29 / 2.51 | 4.04 / 27.19 | 5.24 / 26.59 |
| compact-1 | -0.15 / -0.90 | 49.16 / 19.69 | 49.73 / 20.11 |
| compact-2 | -3.90 / 1.38 | 2.03 / 2.14 | 1.74 / 22.99 |
| stock-2 | -3.05 / 4.83 | 3.38 / 1.42 | 3.11 / 1.63 |
| stock-3 | 0.30 / -85.41 | 9.79 / 22.85 | 7.83 / 24.11 |
| compact-3 | 28.40 / 1069.13 | 64.25 / 20.51 | 64.02 / 38.35 |

Maximum combined drain was 31,321,200 guest ticks (501.14 ms at
62.5 MHz). The counter includes descheduling. Host builds and tests
overlapped some runs. Control variation and the small sample preclude
attributing differences solely to code layout or predicting board costs.

## Capture reuse

The [reader](../../../../xtask/src/qualification/trace_series.rs)
compares both original IPC columns and four total columns across boots,
including swaps between scopes and arms. Older captures contribute only
their reported columns. This detects exact column reuse across captures.
It cannot authenticate the producer or detect arbitrary edits.

The [first fixture](first.gz) edited a ranked sample and failed summary
validation. Editing generation 3 of compact-1 instead preserves summaries
while changing five columns. The [regression](ipc.gz) rejects the pair
on the remaining identical traced IPC column. [All 36 placements](column.gz)
exercise reuse and allow distinct final samples. Substituting stock-1's
log, status and checksum for compact-1 [fails image validation](forged.log.gz).

## Reproduce

Use the [lab setup](../../runbook.md) and [parent and tools](versions.txt).
Set PROOF to this directory's absolute path. Follow order.txt, applying
the patch before compact-1 and compact-3 and reversing before stock-2
and after rx. For rx use test-serial-rx-pressure in place of test-trace-paired.

    gzip -dc "$PROOF/compact.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-nm -S --size-sort _build/qemu_virt_aarch64/child_spawn_parent.o
    gzip -dc "$PROOF/compact.patch.gz" | git apply -R

On the retained revision with REMOTEOS_SDL_BIN configured, run in Bash

    make GUEST_OS=none qualification-trace-compact-replay
    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none policy-check
    make GUEST_OS=none qualification-trace-{call,outline,window,split,short-direct,quick,sporadic-irq,encoded,mid,fixed,duo,joint,blend,release}-replay

[Rust](rust.gz), [host](host.gz), [policy](policy.gz) and
[14 historical replays](historical.gz) passed.
