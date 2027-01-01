# Packed STATUS header under serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Fault criteria](fault-criteria.txt) ·
[Repeat criteria](repeat-criteria.txt) · [Base and tools](versions.txt)

## What changed

The [disposable service patch](fast.patch.gz) checks the complete
seL4 tag, eight-word length, opcode and four-byte argument size before
the general header switch. The original ownership test and response
encoder handle accepted calls. Other headers still enter the generic
decoder. The IRQ badge dispatch precedes both. The linked Arm
[trial](paired/fast-1.asm.gz) compares the tag at 0x40083c and
the full 64-bit register values at 0x400854 and 0x400860. Linked
service text grew from 31,406 to 31,550 bytes. See the corresponding
[control](paired/stock-1.asm.gz). No new privileges or mappings.

The [test parent](../../../../tests/child-spawn/parent_pd.c) used to
report one generic error for any of 1,300 malformed requests. On
failure it now prints a one-based challenge index, transport length,
label, opcode and declared payload size in one buffered row. Only
known synthetic input is printed. A malformed response may contain
residue and is never copied into the diagnostic. The live and offline
receipt check rejects success mixed with a challenge failure.
[Before](before.log.gz) and [after](after.log.gz) exercise that contradiction.

## Reproduction

Use the [Arm lab](../../runbook.md) and a clean disposable checkout
at this change with the recorded SDK, Clang and QEMU. Keep one
build path. These are Arm virt TCG boots on one Cortex-A57 with no
guest OS. Host contention and MCS scheduling contribute to guest
counter time. Each role retains 2 ms per 50 ms and 56 extra refills.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
proof=docs/qualification/dec28/trace-tagfast
make GUEST_OS=none qualification-trace-tagfast-replay
cargo test --locked --offline -p xtask --lib reject_narrowed_status_replies
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 18-28 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 18-28 cargo test --locked --offline -p xtask
```

For live RX tests apply fast.patch.gz, run RX, then apply mr0.patch.gz
and run RX expecting Make exit 2. Reverse mr0, repeat with mr1, reverse
mr1 and fast and run ordinary RX. For the repeat campaign run stock,
fast twice, stock twice and fast, then reverse fast. Commands for each
operation follow. Run only the applicable line per step.

```sh
gzip -dc "$proof/$variant.patch.gz" | git apply -
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
gzip -dc "$proof/$variant.patch.gz" | git apply -R -
```

Capture stdout and stderr together, save the exit code and immediately
hash _build/qemu_virt_aarch64/agentos.img with sha256sum. Log digests
and image pins check these specific runs. A new build path can change
the image. Keep new results separate.

## Excluded series

The [initial campaign](initial/order.txt) crossed a source edit to
the RX-only failure path between fast-1 and fast-2. All six boots
completed but both arms changed image digest. An isolated paired
[object comparison](objects.sha256) compiled the two versions at one
path with the logged fast-2 parent flags and the original include
directory. The .text and llvm-objcopy --strip-debug outputs were
identical. This does not establish full image equality. No initial
timing contributes to the repeat screen.

## Fault results

Both [ordinary RX](paired/ordinary.log.gz) and [candidate RX](paired/rx.log.gz)
passed 41,608 bytes of input, 1,300 malformed challenges, four TX
checkpoints, overflow and recovery. Neither RX boot is a cost sample.

The [MR0 fault](paired/mr0.log.gz) narrowed the opcode at the new
comparison. Challenge 10 supplied 4,294,975,493 (0x100002005).
The [MR1 fault](paired/mr1.log.gz) narrowed the declared payload
size. Challenge 11 supplied 4,294,967,300 (0x100000004). Both emitted
the exact request after generation one's two records and failed in
the parent and launcher with Make exit 2. These are deliberate faults
in separate trial images. The [host test](fault-replay.log.gz) requires
each pinned image, the ordered generation, exact request row and
failure verdict. It rejects altered, duplicated or missing rows, a
different generation and contradictory success. Run independently
with `cargo test --offline --locked -p xtask --lib detect_narrowed_status_requests`.

## Repeat decision

Keep the original serial service. Across the [six repeat boots](order.txt)
all 600 paired generations passed the functional checks and one-second
deadline. The maximum from traced direct start through drain was
31,276,793 ticks (500.43 ms at 62.5 MHz). The first candidate missed
direct p99 and the other two missed direct median rate. Only one
control passed all cost limits. No further 30-boot campaign on this
candidate or system-wide overhead claim follows.

[Measurements](measurements.jsonl) show percent median rate loss /
p99 increase against that boot's plain arm. Limits are strictly below
5 / 10. Negative values indicate faster observations. Each batch
contains 64 calls. Combined ranks the same generation's direct and
batch sum. The variability in stock controls limits causal inference.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| stock-1 | -3.21 / -60.26 | -71.62 / -44.3 | -70.98 / -44.26 |
| fast-1 | 4.83 / 177.37 | 0.93 / 31.91 | 0.83 / 31.75 |
| fast-2 | 16.73 / -97.99 | 1.76 / -0.37 | 1.16 / -0.43 |
| stock-2 | 13.25 / -0.34 | 1.22 / 0.99 | 1.49 / 0.99 |
| stock-3 | -21.17 / -1.33 | 4.83 / 20.54 | 5.83 / 20.6 |
| fast-3 | 16.78 / 2.75 | 2.62 / 19.91 | 2.87 / 19.88 |

[Replay](replay.gz) checked image identity, scheduling, authority,
pressure, ordered decisions, loss, recovery, both RX controls and both
expected failures. It [rejected the initial captures](mixed.log.gz) at the
stock-1 image check. [Host regression](host.gz) passed with 695 xtask
tests and 95 ignored. The [twin and requester-period replays](historical.gz)
also passed. No physical board, full OS gate or formal proof was used.
