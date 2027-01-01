# Recording serial decisions in groups of four

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Word trial](word-criteria.txt) ·
[Substitution test](fault-criteria.txt) · [Tools and base](versions.txt) ·
[Boot order](order.txt)

## Experiment

Both candidates keep the 64 STATUS calls in order. Each call performs
the original eight-word exchange, checks the reply and returns one
approval or denial byte. The traced requester writes four decisions at
a time into its private batch line. The ring still receives a single
75-byte append after the last decision. Both arms share the call body.
The direct source path, one wake per pair, service and collector code,
authority and deadlines are unchanged.

The [quad build](quad.patch.gz) gives the compiler a four-byte copy.
Its [linked code](paired/quad-1.asm.gz) calls batch_decision four
times before branching on trace enable at 0x402468, then uses four
byte stores at 0x402474 through 0x402480. The [word build](word.patch.gz)
stores through an aligned volatile word in the private frame.
[Disassembly](paired/word-1.asm.gz) shows the packing instructions
and one 32-bit store at 0x4024a0. The initial [build failure](initial/word-1.log.gz)
came from initializing a ten-byte field with a terminated string.
The revised build copies the ten prefix bytes explicitly. The failure
produced no timing sample. Linked requester text sizes were 38,260
bytes for [stock](paired/stock-1.asm.gz), 38,408 for quad and 38,376
for word. Moving both arms through a shared helper can change plain
performance too. Cross-boot comparisons in the replay retain the
original controls.

## Reproduction

Use the [Arm setup](../../runbook.md) with the recorded four-board
SDK. Run one QEMU Arm virt Cortex-A57 TCG vCPU with 2 GiB, no guest
OS, the 62.5 MHz architectural counter and 2 ms per 50 ms for each
role. The host uses shared cores. The paired deadline is one second.
Use one private checkout, the same build path for every variant and
a matching CPU set. Run unmodified stock, quad twice, stock twice,
quad again and quad RX. Then run word three times, word RX and the
fault build. Only the fault should return Make status 2.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
proof=docs/qualification/dec28/trace-quad
# For non-stock runs choose quad, word or fault. Apply one patch at a time.
gzip -dc "$proof/$variant.patch.gz" | git apply -
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
# For the separate RX runs use this target instead.
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
sha256sum _build/qemu_virt_aarch64/{loader.elf,agentos.img}
llvm-size _build/qemu_virt_aarch64/child_spawn_parent.elf
llvm-objdump -d _build/qemu_virt_aarch64/child_spawn_parent.elf
gzip -dc "$proof/$variant.patch.gz" | git apply -R
```

Capture exit status and full output separately for each run. The
recorded hashes identify these builds. New paths and toolchains may
change the hashes. Replay the repository captures with a populated
Cargo cache. The [clean export](clean.gz) replay also passed without a pre-existing lockfile. Run it first to generate the lockfile used below.

```sh
make GUEST_OS=none qualification-trace-quad-replay
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 18-28 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 18-28 cargo test --locked --offline -p xtask
```

## Cost results

Each entry gives median rate loss / p99 increase in percent, traced
against plain in the same boot. Negative values indicate faster
observations. The [raw metrics](measurements.jsonl) include both
arms and the maximum drain. The [receipts](paired/) include all 100
pairs per boot. Combined ranks the sum within each generation. Every
boot must stay strictly below 5 / 10 in all three columns.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| stock-1 | -14.05 / -0.36 | 43.31 / -14.82 | 42.86 / -14.94 |
| quad-1 | -27.32 / -5.43 | 1.73 / 48.74 | 1.14 / 48.15 |
| quad-2 | 2.93 / -3.22 | 80.58 / 1.43 | 78.8 / 1.43 |
| stock-2 | 7.97 / -92.07 | -29.63 / 1.55 | -30.9 / 1.59 |
| stock-3 | 4.02 / 610.66 | 5.66 / 34.01 | 6.59 / 33.95 |
| quad-3 | 1.57 / 2.33 | 48.9 / 22.01 | 48.72 / 22.13 |
| word-1 | 4.93 / 310.11 | 2.65 / 64.58 | 2.97 / 64.63 |
| word-2 | 18.4 / 1.78 | 1.67 / -0.5 | 2.09 / 16.77 |
| word-3 | 15.43 / -5.77 | 21.75 / 20.32 | 21.71 / 20.17 |

All 900 pairs finished inside the deadline. Maximum drain was
28,372,788 ticks (453.96 ms). Every candidate and control missed
at least one cost limit. Both RX runs verified 41,608 input bytes,
1,300 rejected requests, four TX checkpoints, overflow and recovery.
The ranges across controls limit attribution. Retain the original
requester and leave the 30-boot cost gate open.

## Substitution detection

The [old reader](before.gz) gave the same error for a missing batch
and an altered decision. The [new reader](../../../../xtask/src/cmd_test.rs)
reports the first mismatched one-based decision for an otherwise
canonical 64-byte approval and denial sequence. It never interpolates
unvalidated bytes in this diagnostic. Malformed or unordered records
still fail. The [position sweep](after.gz) flips each decision in all
100 generations, including both directions, and checks rejection of
an escape sequence. The [earlier fault](../../dec25/trace-loop/)
also identifies decision 1 of batch 32 on replay.

The [fault patch](fault.patch.gz) changes the fourth reply code in
batch 13 from D to A just before the grouped store. The [live
launcher](paired/fault.log.gz) returned Make status 2 and reported
`batch trace 13 decision 4 expected D got A` without publishing batch
or combined costs. The [replay](final.gz) checks each reader
independently, verifies all 100 payloads against the one expected
change and requires the failed launch and matching image identity.
Negative tests on disposable copies rejected a [second change](extra.gz)
in batch 14, [swapped decisions](swapped.gz) in batch 13, a [missing
timing row](missing.gz) and [quad receipts substituted for word](mixed.gz).

[Host checks](host.gz) passed, including 697 xtask tests with 97
ignored by default. The [tagfast, request40, call-spans and twin
replays](historical.gz) passed. These changes affect the host reader
and test evidence. The experimental parent patches have been reversed.
This experiment ran no physical tests or new full OS gate.
