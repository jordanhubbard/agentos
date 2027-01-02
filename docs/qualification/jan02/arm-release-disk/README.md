# Release polling on a paired Arm virt disk boot

[Criteria](criteria.txt) · [Inputs](versions) · [Direct loader screen](../arm-release-uart/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

Two QEMU targets and two private Linux SSH managers run on one x86
host. A uses the original debug disk. B uses Microkit 2.3.1 release
with the 5 ms UART polling schedule. The first worker keeps 2000 µs
every 10000 µs. This is a joint comparison of the SDK profile and
polling schedule. It cannot attribute differences to either alone.

**Correction to the storage description in the criteria.** The existing
Arm virt media layout is MBR with FAT at offset 1048576. QEMU attaches
it read-only. PC99 uses GPT with a disposable QEMU snapshot over the
pinned base. This does not test a GPT Arm disk or read-only PC device.
No partition conversion, physical device, installed journal, Pi firmware
or two-host run is involved.

The [build](build.gz) and [repeat](second.log.gz) use U-Boot 2024.07
with the existing length and hash check, rebuilt against the exact Arm
payload. The candidate's [pins](candidate.sha256) are private to this
test. Stock pins remain in boards/qemu-aarch64/admission.sha256.
Each trial checks the staged disk and firmware and independently extracts
agentos.img with mcopy. A waits for its debug UART message. Release has
no debug printing, so B waits for U-Boot's payload match and jump to
0x70000000. That handoff alone cannot establish successful execution.
The PC workflow runs before the six-frame Arm exchange. Both arms need
the same service and reconciliation evidence for success.

## Repeat

Follow the [direct loader build](../arm-release-uart/) through
arm-release-uart-image. Retain ARM_PERIOD_OUT, MGMT_DEPS, MGMT_PROFILE
and the offline build environment. Set MGMT_ARM to the verified stock
admission directory and PC99_ADMIT_DISK to the 66 MiB PC99 admission
image per the [existing pair test](../../jan01/arm-progress-topology/).
ARM_DISK_INPUT must contain the pinned boot.tar.gz and pi.raw from the
[offline board build](../../../../boards/qemu-aarch64/control.mk).
Use absolute paths, the AArch64 GNU cross compiler, Bison, Flex, M4,
mtools and Linux KVM. For locally unpacked packages see the
[tool environment](../../jan01/usb-rebuild/).

```sh
set -eu
umask 077
lab=$(mktemp -d)
export ARM_DISK_OUT="$lab/disk"
make GUEST_OS=none arm-release-uart-disk
MGMT_RESULT="$lab/faults" make GUEST_OS=none test-arm-release-disk-refusal
MGMT_RESULT="$lab/live" taskset -c 16-23 make GUEST_OS=none test-arm-release-disk
```

## Observations

**Keep the existing defaults.** The [paired series](live/screen.json)
[exited 2](series.gz). Every PC returned its reconciled 32-call receipt.
The release combination missed the four-pass criterion.

| Arm profile | Passed | Fourth counts in order | Worst submission (ms) |
|---|---:|---|---:|
| Stock debug | 1/4 | 2652, 3085, 5496, 1688 | 1601.172 |
| Release with 5 ms polling | 3/4 | 8215, 8435, 3258, 4193 | 1382.034 |

The [fifth boot](live/5-release-uart/arm-submission.json) reached
3258 from 264 in a reported 500097301 ns interval. Its [separate
inspection](live/5-release-uart/arm-refusal.json) required fencing.
Even the last candidate cleared the 4096 floor by just 97. Between
observations of the third and fourth replies, TCG thread CPU time
was 173.22 ms for boot five and 173.62 ms for boot eight. Those
samples bracket serial output, include non-worker activity and cannot
identify the source of the variance. Reported submission maxima include
SSH and exclude subsequent lookup. Do not combine these samples with
the direct-loader results.

The [fault tests](fault.log.gz) passed the [separate criteria](refusal-criteria.txt).
Same-length [corruption](refusal/changed.serial.gz) reached hash refusal.
The [one-byte extension](refusal/extended.serial.gz) and [replacement debug
image](refusal/debug.serial.gz) stopped at the length check. All returned
to the U-Boot prompt without a payload jump. A prompt allows local operator
commands. These checks do not establish secure boot or console isolation.

After capture the harness factored the PC serial check for use in both
live placement and archive replay. It also factored the disk arguments
and staging and simplified marker selection. No target source changed.
The [management tests](management.gz) passed 84 with 105 ignored.
Replay checks altered handoffs, image and launcher substitution and
PC challenge mismatch, including a short Arm trial. [Host checks](host.log.gz)
passed. To replay these observations without launching QEMU run

```sh
cargo test --locked --offline -p xtask --test management -- --exact period::disk::replay_disk_pair
```

A [separate final-source check](final/result.json) passed with 6544
at reply four. It is excluded from the eight-run comparison. With
the same variables and a new directory run

```sh
ARM_DISK_PROFILE=release-uart MGMT_RESULT="$lab/final" taskset -c 16-23 \
    timeout -k 10 300 cargo test --locked --offline -p xtask --test management \
    -- --ignored --exact period::disk::placement --nocapture
```
