# One capacity check for two independent trace publications

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base and tools](versions) · [Order](order.txt) ·
[Logs and image hashes](paired/) · [Measurements](measurements.jsonl)

## Decision

Keep the original producer. Only space-3 met all six limits. All three
candidate boots passed the direct rate and p99 checks, but space-1 lost
24.39% batch throughput and space-2 increased batch p99 by 25.94%.
The separate sustained RX boot missed both direct checks. No 30-boot
campaign was triggered. All seven runs met the one-second deadline.

Cells show median rate loss / p99 elapsed time increase as percentages.
Strict limits are below 5 / 10. Negative values favor tracing. The sum
combines direct and batch intervals within each generation. Post is
the median interval from STATUS return through validation and any
publication, in plain / traced guest ticks. It includes scheduling delays.

| Boot | Direct | Batch | Sum | Max drain (ms) | Post (ticks) |
| --- | ---: | ---: | ---: | ---: | ---: |
| stock-1 | 3.90 / -0.07 | 47.94 / 1.79 | 47.20 / 1.56 | 446.99 | 47.5 / 152.5 |
| stock-2 | 28.19 / 4.30 | 2.45 / 23.51 | 30.19 / 23.47 | 400.83 | 38 / 133 |
| stock-3 | -2.91 / -98.90 | 2.10 / 24.13 | 0.78 / 24.11 | 350.58 | 29.5 / 96.5 |
| space-1 | -15.63 / 1.68 | 24.39 / 3.88 | 24.36 / 3.94 | 551.18 | 43 / 127 |
| space-2 | 3.58 / -96.68 | -2.56 / 25.94 | -1.90 / 25.83 | 452.11 | 31.5 / 95 |
| space-3 | -1.84 / 3.35 | 0.39 / -15.36 | -0.07 / -15.30 | 409.08 | 38 / 100 |
| rx | 24.04 / 107.72 | 0.20 / -54.13 | 0.57 / -45.67 | 350.50 | 57 / 231 |

These are single-host TCG observations. Even the three stock boots
missed at different ranks. The traced post-return medians overlap.
No causal speedup, hardware guarantee or release qualification follows.
See [recomputed costs and cross-boot comparisons](replay.gz).

## Mechanism and boundaries

The [experimental patch](space.patch.gz) uses a [private helper](pair_space.h).
One producer checks room for 94 contiguous bytes and the unused
separator. It writes and releases the 19-byte peer event immediately.
A private nonzero token identifies the following span. Only this producer
can advance head. The consumer may free space before the producer
releases the 75-byte batch. A short or wrapped span uses the original
append operations, including their partial-write and loss semantics.
No other producer append or reset is allowed between calls. This
assumption limits the experiment to the finite paired test. Both arms
retain the full STATUS exchanges, four denials in each group of 64,
one shared wake per pair, and the unchanged baseline and reservations.

In the [linked candidate](paired/space-1.asm.gz), the first acquire
at 0x4021d0 precedes the head and space comparisons at 0x4021e4
and 0x402204. The direct release is at 0x4022b0. The reserved path
copies at 0x4026ec and releases at 0x402718. The fallback reloads
tail at 0x402740. Requester text grew from 38,260 to 38,592 bytes.
Static instructions identify available paths, not execution counts.

## Regression coverage

The [page comparison](check.c) checks all 4,080 offsets, eight
capacities and four consumer positions after a successful first append.
The [threaded test](../../../../tests/platform/test_log_handoff.c)
starts with a partial append and enough lost writes to wrap the counter.
After acquiring that counter the reader verifies the retained 4,079
bytes, then releases space in fragments while the producer publishes
50,000 pairs. Both writers passed [GCC, Clang and Clang ASan/UBSan](host-rings.gz).
The candidate passed [GCC ThreadSanitizer](tsan.gz). These host tests
do not establish Arm memory ordering on hardware.

[Twenty previous suites](targets.txt) passed the [stricter checkpoint
check](archive.gz) and the [delayed IRQ challenge](challenge.gz).
Moving the recovery receipt from after batch 99 to after batch 100
preserves TX and summary counts and must fail the joint ordering check.
The new pilot replay checks image identity and excludes RX from the paired
cost comparison. The [clean export](clean.gz) needed no Arm SDK.

The [host and xtask suites](host.gz) passed. Five separate QEMU checks
on stock covered [collector failure](test-log-collector-fault.gz),
[fairness](test-log-fairness.gz) and [isolation](test-log-isolation.gz).
The experiment changes no shipped kernel or requester code.

## Reproduction

Use the [Arm setup](../../runbook.md), an initialized checkout, the
recorded SDK in MICROKIT_SDK, a populated Cargo cache and one Arm
virt Cortex-A57 vCPU under TCG. The counter runs at 62.5 MHz. The
host CPU mask refers to this shared Linux host. Some host regressions
ran on cores 16 to 21 during acquisition. In a disposable checkout
follow [order.txt](order.txt), applying the patch for space and RX
and reversing it before stock. Keep a single build path.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
proof=docs/qualification/dec28/trace-pair-space
# Apply once when entering the candidate runs.
gzip -dc "$proof/space.patch.gz" | git apply -
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
# For the separate RX capture use this target.
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
gzip -dc "$proof/space.patch.gz" | git apply -R
# Repeat test-trace-paired without the patch for controls.
make GUEST_OS=none test-log-ring-host qualification-trace-pair-space-replay
make GUEST_OS=none $(cat "$proof/targets.txt")
make GUEST_OS=none CC='clang -fsanitize=address,undefined -fno-sanitize-recover=all' test-log-ring-host test-trace-pair-space
make GUEST_OS=none CC='gcc -fsanitize=thread -fno-pie -no-pie' test-trace-pair-space
make test-host
cargo test --locked --offline -p xtask
for t in test-log-collector-fault test-log-fairness test-log-isolation
do
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300
done
```
