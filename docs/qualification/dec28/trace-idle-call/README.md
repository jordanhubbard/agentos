# Checking fixed STATUS replies directly in the requester

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance criteria](criteria.txt) · [Tools and base](versions) ·
[Launch times](launches) · [Logs and image digests](paired/)

## Receiver and trust boundary

The [previous register experiment](../trace-mr-call/) converted the
eight reply words into a general response. This [candidate](candidate.patch.gz)
keeps the same transport but uses the requested slot to select the only
permitted response. The fixed-pressure requester has no RX grant and
does not write through its serial slot. Its own slot must return OK,
115200 baud, zero counters and zero flags. Slot zero belongs to the
collector and must return BAD_SLOT. Both cases require all eight words,
the matching label, no extra or unwrapped caps and zero padding. Both
timed arms execute the same CallWithMRs exchange and decisions use
the returned opcode. The active service, allocation, scheduling, IRQ,
collector and ring are unchanged. Dynamic RX keeps its general decoder.

The first [object](initial.asm) staged reply words on the stack for
vector loads. Volatile accesses to IPC buffer words 4–7 removed those
vector loads in the [second build](idle.asm). Both builds rejected
[an injected RX count](counter.patch.gz) in QEMU. See [initial failure](initial-fault.gz)
and [final failure](fault.log.gz). The receiver instruction listing
matches the [uncorrupted candidate](paired.asm). Relative to
[stock](stock-1.sizes), [run_generation plus idle_exchange](idlecall-1.sizes)
shrunk by 428 bytes. This comparison covers only those functions.

The [host check](expected.c) compares the patched contract to the
existing frame decoder, idle invariant and requested decision. It
exercises all combinations of success and denial label, opcode, length
and data, each single-bit change across the 12 fields, and both
requested outcomes. GCC and Clang each passed 24,608 comparisons. The
[first build](oracle.gz) lacked the host selection define. The
[corrected run](after.gz) also tests the exact acceptance count.

## Cost and decision

Keep stock. All six paired boots passed the functional checks for
100 generations. None met all six cost limits. The table shows
median rate loss / p99 latency increase in percent compared with the
plain arm in that boot. Negative values favor tracing. Each pair must
be below 5 / 10 respectively. Maximum drain is in milliseconds with
a separate one-second deadline. These are sequential QEMU Arm virt
runs on a shared host. Other builds ran concurrently on separate
cores. This experiment cannot establish a hardware performance bound.

| Boot | Direct | Batch | Combined | Max drain |
| --- | ---: | ---: | ---: | ---: |
| stock-1 | 17.02 / −96.93 | 48.84 / 25.40 | 48.65 / 25.38 | 355.19 |
| idlecall-1 | 24.98 / −6.25 | 48.49 / 0.41 | 47.30 / 0.39 | 551.22 |
| idlecall-2 | 2.31 / 11.42 | 5.88 / 0.46 | 6.69 / −0.84 | 150.75 |
| stock-2 | 2.50 / 2625.76 | −133.81 / 1.88 | 37.19 / 1.93 | 94.01 |
| stock-3 | 5.84 / 72.60 | −258.49 / 5.39 | −49.08 / 5.08 | 343.28 |
| idlecall-3 | 10.83 / 8.86 | 1.16 / −14.73 | 2.13 / −14.66 | 353.50 |
| RX (separate) | 18.74 / −49.74 | −42.42 / −59.75 | −40.51 / −54.96 | 351.75 |

Batch and combined p99 met their limits on all three candidate boots.
Each candidate missed at least one direct limit. No fresh 30-boot
campaign was admitted. The RX regression checked 41,608 bytes, 1,300
rejections and four TX checkpoints using the general STATUS receiver.

## Validation and reproduction

[Host tests](host.gz), formatting and [xtask](xtask.gz) passed.
The library suite ran 637 tests and ignored 85. All [46 replays](legacy.gz)
passed. The [checkout replay](replay.gz) matched the SDK-free pilot
rows and reproduced both historical 30-boot cost failures. The
[restored stock boot](restore.gz) matched the original SHA-256 and
passed all six cost limits once outside the trial. No full OS gate
or physical hardware tests ran.

Two [regression tests](before.gz) failed on the old evidence reader.
Conflicting idle and status records with extra whitespace escaped
detection alongside canonical records. The reader now recognizes those
fragments for rejection and still requires the original complete lines.
A parent failure also disqualifies the STATUS receipt. The new replay
checks the corrupt image, exact failure, launcher exit and both ordinary
and RX receipts. The [SDK-free replay](clean.gz) requires cached Cargo
dependencies, a lockfile, a C compiler and patch.

```sh
cargo test --offline -p xtask
make GUEST_OS=none test-trace-idle-call-host qualification-trace-idle-call-replay
make GUEST_OS=none test-trace-idle-call-host CC=clang
make test-host
```

For fresh runs use an initialized disposable checkout of the revision
in [versions](versions), the [Arm SDK environment](../../runbook.md)
and an absolute DATA path pointing at this evidence directory.
Adjust host affinity as needed. Preserve failed outputs and reverse
only applied patches if interrupted. The fault run must fail for
the named reason. Running these same commands with initial-candidate
in place of candidate reproduces the first receiver fault test.

```sh
set -eu
work=$(mktemp -d)
gzip -dc "$DATA/candidate.patch.gz" > "$work/trial.patch"
gzip -dc "$DATA/counter.patch.gz" > "$work/counter.patch"
git apply "$work/trial.patch"
git apply "$work/counter.patch"
rc=0
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired \
    QEMU_TEST_TIMEOUT=300 > "$work/fault.log" 2>&1 || rc=$?
test "$rc" = 2
grep -Fx '[child-spawn-parent] FAIL unexpected fixed STATUS frame' "$work/fault.log"
git apply -R "$work/counter.patch"
git apply -R "$work/trial.patch"
for n in $(cat "$DATA/order.txt")
do
    case "$n" in
        idlecall-1|idlecall-3) git apply "$work/trial.patch" ;;
        stock-2) git apply -R "$work/trial.patch" ;;
    esac
    target=test-trace-paired
    if test "$n" = rx; then target=test-serial-rx-pressure; fi
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" \
        QEMU_TEST_TIMEOUT=300 > "$work/$n.log" 2>&1
done
git apply -R "$work/trial.patch"
git diff --exit-code
```
