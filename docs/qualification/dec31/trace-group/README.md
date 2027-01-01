# One collector WRITE for two complete records

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [UTC order](order) · [Lab](base) ·
[Reader parent](reader) · [Environment](versions)

## Question

The [drain probe](../trace-asym-drain/) observed waits overlapping
collector WRITEs, and [optimizing direct publication](../trace-lanes/)
left batch p99 misses. Can a single synchronous WRITE help while the
requester remains byte-identical? The [twin](../../dec28/trace-twin/)
and [both ends](../../dec28/trace-both-ends/) trials changed both
participants. Here the [patch](trial.patch.gz) is just the collector
hunk from the latter. Compare [candidate](group-1.asm.gz) and
[stock](stock-1.asm.gz) linked collectors.

The collector can consume a second line from the same snapshot and
turn if two records remain in its allowance, the remaining bytes fit
the TX slot after a second tag, and a private fragment cannot overflow.
It keeps a trailing fragment private. A valid BUSY response confirming
at least the first full tagged line leaves only the second unconfirmed.
An ambiguous response leaves both unconfirmed. Neither path retries
the bytes. One incomplete pair must not suppress the loss report
before the next successful message.

## Validation

The [host test](../../../../tests/platform/test_log_serial.c) exercises
the real serial dispatcher with an emulated UART sink. In the paired
build it checks 65025 adjacent length pairs, every stall prefix across
the tagged 19-byte and 75-byte records, all ring offsets, turn limits
and interleaving. Five new tests alter only the reply after the sink
accepts both complete records. They truncate the reply, shorten a
success count, disagree on BUSY and status, or report a BUSY count
equal to or greater than the original request. Each requires exactly
one WRITE, two uncertain records, one subsequent loss notice and the
next record without retransmission. This host fault injection does
not exercise the kernel IPC envelope.

The [first build](clang.gz) rejected an unused parameter in the plain
configuration. The dedicated host target now permits that warning.
[GCC](final-gcc.gz), [Clang](final-clang.gz) and [Clang ASan/UBSan](final-san.gz)
cover the plain and configured builds. The target extracts the collector
into a private directory and applies the existing expected-WRITE-count
changes with zero fuzz.

## Reproduction

Use the [lab setup](../trace-asymmetric/#reproduction) at the recorded
lab revision. Use trial.patch.gz only on group and rx launches. Reverse
it after each launch. Follow the recorded order and the same timeouts
and CPU set. In addition to the three files per boot, record the
linked identities immediately after each successful launch, before
applying another patch, from the root of the lab.

```sh
sha256sum _build/qemu_virt_aarch64/{child_spawn_parent,log_drain}.elf >"$SCHED_WORK/paired/$n.elf"
```

The .elf receipts are text. Use llvm-objdump -d on log_drain.elf
for the first stock and candidate builds. In this checkout unset
SCHED_WORK for the saved archives or point it to a new run.

```sh
make GUEST_OS=none test-trace-group CC=gcc
make GUEST_OS=none test-trace-group CC=clang
make GUEST_OS=none test-trace-group CC="clang -fsanitize=address,undefined -fno-sanitize-recover=all"
make GUEST_OS=none qualification-trace-group-replay
make GUEST_OS=none qualification-trace-group-screen
cargo test --offline --locked -p xtask --lib stock_schedule_does_not_authorize_private_code -- --nocapture
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Results

One Arm virt TCG vCPU. Active 2/50 ms contexts, one signal, 100
generations under pool pressure per boot and one direct plus 64
batch requests per arm. Each cell shows median rate loss / p99
increase in percent relative to the untraced arm in that boot.
Negative values favor tracing. Require all six below 5 / 10 before
rounding. Guest ticks at 62.5 MHz include scheduling and host delays.

| Boot | Direct | Batch | Combined | Max drain ms |
|---|---:|---:|---:|---:|
| stock-1 | 3.89 / 1627.47 | 4.08 / 0.22 | 5.49 / −23.08 | 300.76 |
| stock-2 | 2.05 / 447.19 | 2.00 / 23.52 | 4.33 / 23.53 | 349.39 |
| stock-3 | 4.85 / 1720.42 | 1.77 / 97.08 | 2.43 / 97.09 | 499.06 |
| group-1 | 2.14 / −98.29 | 0.91 / 3.26 | 0.45 / 3.34 | 357.04 |
| group-2 | 5.61 / 6.40 | 1.65 / −18.42 | 1.73 / −18.96 | 299.53 |
| group-3 | −0.77 / −99.09 | −0.64 / −2.06 | −0.96 / −2.07 | 346.03 |

All three candidate boots met both batch and both combined limits.
Group-2 missed direct rate. Its plain and traced direct medians were
2833.5 and 3002 ticks, with IPC medians of 2798.5 and 2871.5 and
post-return medians of 32.5 and 123.5. These ranks can come from
different generations. The traced batch p99s were 200.17, 200.38
and 200.32 ms. Untraced p99s ranged from 193.85 to 245.61 ms, so
a favorable percentage need not mean a faster absolute batch.

The collector can only combine lines it finds ready together. The
QEMU receipts establish ordered output, with no direct count of
combined WRITEs. The host fixture counts actual calls to the serial
dispatcher. Neither establishes a physical UART latency guarantee.

## Verdict and regression evidence

All eight [boots](paired/) passed protocol including RX recovery and
restored stock. [Replay](replay.gz) verified the linked identities
and checked uniqueness against earlier captures.
The [cost screen](screen.gz) exited 2 at two of three candidate
passes and zero of three stock passes. DIRECT_BUDGET gives 111 ticks
of uniform post-return work at the group-2 IPC ranks for the rate
limit. Its observed first/second post medians were 137 and 116.5 ticks.
That fixed-rank bound motivates testing the [previous writer](../trace-lanes/)
together with grouping. It cannot predict a new boot.

The ordinary reader [admitted](before.gz) the earlier twin trial.
The [expanded test](guard.gz) now excludes all 22 known private code
images in its fixture, including the paired collectors and RX boots.
[Substitution](wrong.gz) of stock-1.elf for group-1.elf in a fresh
copy under SCHED_WORK failed replay on the link check. These records
assume trusted local storage. [Host checks](host.gz) passed with
687 focused tests and 177 ignored. [Previous replays](regress.gz)
passed for lanes, twin, endpoints and turn-tag. No production change,
30-boot campaign, new OS gate or physical claim.
