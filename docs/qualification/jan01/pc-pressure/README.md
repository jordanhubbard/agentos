# PC99 pressure on the keyboard-installed pair

[Criteria](criteria.txt) · [Environment](environment.txt) · [Pins](SHA256SUMS) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

**QEMU only.** Three fresh installations passed both placements on this
Intel host. One of two additional kit runs failed before admission.
Keep the pressure profile experimental and use
the original disk for TCG. Neither disk qualifies an HP Ryzen or Pi 5.
The Arm payload is for QEMU virt. The local x86 UEFI setup has a USB
keyboard, no network and no SSH. The subsequent administrative shells
run on separate, temporary management VMs.

## Why another disk

The [previous fast run](../primary-host-cpu/fast/runtime/pc.serial.gz)
consumed 880 + 20 µs. The [root check](../../../../kernel/agentos-root-task/src/pc99_survivor.h)
requires two positive samples totalling strictly more than 1000 µs.
[The client](../../../../tests/platform/pc99_ipc.c) has no syscall or
yield in the pressure loop. For this profile the [build](../../../../kernel/agentos-root-task/Makefile)
generates a private client with 15 million iterations instead of five.
The [disassembly comparison](disassembly.diff) shows the two loop
comparison immediates. The normal source stays byte-identical because
even source changes with no runtime effect can alter the pinned debug
image. The configuration stamp tracks the switch. No change to the
1 ms per 100 ms reservation, verifier, deadlines, capabilities, 32 calls,
fault, suspension or teardown. A fixed trip count still gives no portable
lower bound on consumed time.

| Trial and CPU mask | Combined µs, first / second | PC launch to reply µs | Arm after counter |
|---|---:|---:|---:|
| [first](first/result.json) 0,2,4,6 | 2883 / 2869 | 1977527 / 2180136 | 14978 / 15182 |
| [second](second/result.json) 8,10,12,14 | 2825 / 3467 | 1910994 / 2267734 | 13287 / 14428 |
| [third](third/result.json) 16,18,20,22 | 5343 / 4776 | 2454668 / 2258429 | 7627 / 7246 |

[Start times](order) overlap. These are process affinities on a shared
host. They do not isolate host contention or establish a speedup.
Each installation cancelled without writes then confirmed both target
disks. Both rounds used the installed files, with four new managers per
trial. Second-round submissions withheld the replies, then inspection
reconciled both. See each trial's keyboard.json, runtime and second
directories. Replay checks the KVM launch, pressure, PC challenge,
manager IDs, request identities, Arm wire transcript and progress
(after greater than before and at least 4096). Replay checks archived
observations and cannot independently establish their provenance.

All four standalone admission suites passed grant, opcode, mismatch,
partial and silent cases. TCG grant took 4985 ms [before](baseline/events.jsonl.gz),
10533 ms [with pressure](candidate/events.jsonl.gz), 4815 ms
[after switching back](restored/events.jsonl.gz), and 20025 ms in the
[separate checkout](clean/events.jsonl.gz). Both default hashes matched
the existing pin. Both pressure hashes matched the [new pin](../../../../boards/installer/pc-pressure.sha256).
Both [original](bad-primary.gz) and [pressure](bad-pressure.gz) setups
refused the other disk with exit 2. Longer TCG grant times are a reason
to keep the candidate out of the default placement path.

## Reproduce

Use [primary installation prerequisites](../primary-install/#reproduce)
for MGMT_DEPS, USB_MODULE, the compact manager, OVMF, PRIMARY_OUT
with the Arm disk and virtboot firmware. Use the SDK in environment.txt.
Run from the repository root on a disposable KVM host with the listed
CPU IDs. All output paths below are private scratch.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    work=$(mktemp -d)
    make GUEST_OS=none qualification-pc99-admit
    make GUEST_OS=none qualification-pc99-pressure >"$work/build"
    evidence=$(awk '/^Qualification evidence:/{print $3}' "$work/build")
    export USB_ADMISSION_INPUT="$work/inputs" INSTALLER_OUT="$work/setup"
    mkdir "$USB_ADMISSION_INPUT"
    cp "$evidence/agentos-pc99.raw" "$USB_ADMISSION_INPUT/pc99.raw"
    cp "$PRIMARY_OUT/qemu_virt_aarch64.raw" "$USB_ADMISSION_INPUT/arm-virt.raw"
    make GUEST_OS=none qualification-pc99-admit
    make GUEST_OS=none installer-usb-pressure-local
    export INSTALLER_SHA256=$(head -c64 "$INSTALLER_OUT/SHA256SUMS")
    mkdir -p "$work/only/virtboot"
    cp "$PRIMARY_OUT/virtboot/u-boot.bin" "$work/only/virtboot/"
    export PRIMARY_OUT="$work/only"
    unset USB_ADMISSION_INPUT PC99_ADMIT_DISK MGMT_ARM MGMT_PUB
    for mask in 0,2,4,6 8,10,12,14 16,18,20,22; do
      MGMT_RESULT="$work/$mask" taskset -c "$mask" make GUEST_OS=none test-primary-pressure
    done
    make GUEST_OS=none test-primary-pressure-replay test-primary-host-replay

The loop above serializes the trials for convenience. For the original
overlap start the same commands in separate shells at the offsets in
order, with distinct MGMT_RESULT paths. The live trials used an existing
PRIMARY_OUT for virtboot/u-boot.bin. No loose Arm disk was available
there. To use a retained four-file kit set both INSTALLER_OUT and
PRIMARY_OUT to its directory and verify SHA256SUMS first.

## Additional checks and failure

The [original TCG control](control/result.json) passed both rounds
using test-primary-placement on CPUs 0,2,4,6. For a separate packaging
check we copied just the four listed files to a new directory and
verified SHA256SUMS. Using that directory for both inputs on CPUs
0,2,4,6 gave one failure followed by one pass.

* [First kit attempt](retained/result.json) verified both disks and
  then refused placement. The [launch](retained/runtime/host.json)
  to error interval was 13,427,526 µs. The [serial capture](retained/runtime/pc.serial.gz)
  contains 113 bytes of screen controls, no admission challenge and no
  pressure measurement. [SSH authentication](retained/runtime/pc.admin.gz)
  succeeded. The [helper](../../../../tools/management/pc.c) sets a
  13 second alarm and waits for the challenge before writing the request.
  The timing is compatible with this alarm. Neither a signal receipt
  nor the underlying reason for the absent challenge was captured.
  No second round. Keep the placement unconfirmed and discard this
  disposable environment. Never infer safe resubmission from an SSH error.
* [Fresh repeat](repeat/result.json) used new scratch disks with the same
  kit, affinity and deadlines. Both rounds passed at 2823 and 2675 µs
  combined pressure. PC launch to reply took 1114520 and 2189339 µs.

Overall four of five KVM installations completed both placements.
There were eight successful PC pressure checks and one unconfirmed
launch. Preserve the three predeclared results separately. The kit
is suitable for reproducing this experiment. Startup reliability is open.

[Archive replay](archive-final.gz) includes the earlier 900 µs refusal,
the failed kit attempt, fresh repeat and original TCG control.
[Management tests](management-final.gz) passed 60 with 85 ignored.
[Host tests](host-final.gz) passed including 754 focused xtask tests
with 214 ignored. Commands from the same environment were

    cargo test --locked --offline -p xtask --test management
    taskset -c 16-23 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    timeout -k 10 3600 taskset -c 24-31 make gate QEMU_TEST_TIMEOUT=300

The failed PC transcript was identical to the first 113 bytes of all
eight successful KVM captures. Each success continued with
`BdsDxe: loading`. This locates the last observable output before
firmware reported loading the disk. It does not prove where execution
stopped. Compare each successful log with the retained one using
`cmp -n 113` on the decompressed files.

The [first gate](gate.gz) exited 2 after 24 board PASS records.
Arm test-serial-rx [generation 26](overrun.json) exceeded one second
by 5,718,470 ticks at 62.5 MHz (91.496 ms). The plain batch took
56,918,925 ticks. The first expired boundary was before signal.
The PC pressure profile is not enabled for this Arm workload. Retain
this miss under [issue 492](https://github.com/jordanhubbard/agentos/issues/492).
A fresh full run used the same command with CPUs 0,2,4,6. These are
different affinity masks. Neither run establishes a causal effect of
affinity. Only the archive tests, their Make entry and documentation
were added after the first gate began.

The [second gate](fast-gate.gz) exited zero with 47 board PASS records,
including serial RX and the [two-guest VNET proof](vnet.json).
This is one complete regression run. It does not qualify the separate
30-boot tracing cost objective or remove the first deadline miss.
