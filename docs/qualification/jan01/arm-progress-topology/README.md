# Arm admission by boot path and peer configuration

[Original criteria](criteria.txt) · [Affinity criteria](affinity-criteria.txt) · [Host and inputs](environment.txt) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The Arm worker missed its original 4096 minimum on direct load without
another target, on disk without another target and on direct load with
a PC99 peer. Neither the PC nor disk boot is necessary for a short run.
Both paired disk boots in the [first series](live/summary.json) passed.
The [earlier installed boot](../saved-arm-submission/boot-5/) shows
that this combination can also fail.

## What changed

The [host harness](../../../../xtask/tests/management/period.rs) now
compares two ways of starting the same stock Microkit 2.3.1 debug
image. Direct load uses the QEMU loader at 0x70000000. Disk boot
uses the pinned U-Boot build and a read-only virtio disk. Its FAT
payload matches the direct image. Both paths require the Arm management
UART marker. Disk boot must also report one verified payload before
that marker. The first series compared the extracted FAT payload with
the loader image once before launch. The final recipe checks it
on the already pinned private copy for each disk launch.

A paired trial runs the existing PC99 workload and separate SSH managers,
including the 32 PC calls, access denials and receipt reconciliation.
It includes the delay before Arm submission and two-member placement.
A single trial has only the Arm target and its manager. Each successful
Arm job needs all six wire replies, progress, a stable stop and matching
inspection. Failed short submissions retain the original verdict,
diagnostic lookup and actual counters. Each trial starts from new private
copies and new management identities. The experiment does not resume
any saved journal. No earlier failed generation is resubmitted.

This comparison cannot separate the effect of peer load from the extra
setup time or placement work. Host CPUs were shared. The repeated
reverse order is a small sample. It does not demonstrate reliability or
prove that either boot path improves execution.

## Observations

The [observer](../../../../xtask/tests/management/period/topology.rs)
polls the length of QEMU's private control transcript about every 2 ms.
It samples the TCG thread after detecting replies three and four. It
neither reads the management socket nor sends control bytes. Each row
includes the previous poll, observation start and scheduler sample end
in monotonic nanoseconds since the observer started. Console evidence
is stored as exact gzip-compressed bytes. Binary control.tx is exact.

Deltas describe the interval between host observations of replies.
They do not measure the exact 500 ms manager wait, the worker's own
CPU time or seL4 scheduling charges. Instrumentation can affect timing.
For example, the first direct run reached 1982 with 164.7 ms of vCPU
execution and 5.5 ms of runnable wait. The next paired disk run reached
6087 with 154.7 ms of execution and 2.4 ms of wait. More aggregate
vCPU time alone did not correspond to more worker progress here.

## Reproduction

Use the [period lab](../arm-progress-period/) Linux KVM dependencies,
including the pinned SDK, plus mtools and taskset. MGMT_ARM must contain
the [admission files](../../../../boards/qemu-aarch64/admission.sha256).
Use an independent, private copy of the PC admission disk for
PC99_ADMIT_DISK. The [recorded hashes](environment.txt) identify all
three files. No block devices are used. Run from the checkout with
fresh private scratch. CPU numbers describe this host only.

    set -eu
    umask 077
    export TMPDIR=/var/tmp MGMT_PROFILE=compact CARGO_NET_OFFLINE=true
    export MGMT_DEPS MGMT_ARM ARM_INPUTS PC99_ADMIT_DISK
    unset AOS_TEST_ADDRESS AOS_PC99_DISPLAY
    lab=$(mktemp -d)
    export ARM_PERIOD_OUT="$lab/images"
    make GUEST_OS=none arm-progress-images
    for series in live fixed; do
        goal=test-arm-progress-topology
        if test "$series" = fixed; then goal=test-arm-progress-affinity; fi
        rc=0
        MGMT_RESULT="$lab/$series" taskset -c 16-23 make GUEST_OS=none "$goal" || rc=$?
        echo "$series exit $rc"
        cat "$lab/$series/summary.json"
    done
    MGMT_RESULT="$lab" make GUEST_OS=none test-arm-progress-comparison

A nonzero series status retains the failure. Inspect logs even if there
is no summary. Comparison requires a complete set including verifiable
short failures. The first series acquired the raw evidence before the
summary reader was added. Its separate replay returned 101 because
the series failed. No system image, kernel configuration, production
CPU mask, SSH policy or workload acceptance threshold has changed.

## CPU affinity experiment

The [second series](fixed/summary.json) restricted the Arm QEMU process
including its event loop to CPU 16 with taskset before exec. The PC and
managers kept CPUs 16–23. Before placement the reader checked the actual
TCG thread's CPU mask and ID. No reservation or isolation of that Linux
CPU is implied. This treatment jointly changes competition, migration
opportunities and potential cache locality.

| Arm boot and peers | Inherited passes | Restricted passes | Minimum count inherited / restricted | Maximum submission ms inherited / restricted |
|---|---:|---:|---:|---:|
| Direct, alone | 0/2 | 1/2 | 1982 / 4059 | 1107.6 / 1975.6 |
| Disk, alone | 0/2 | 2/2 | 1851 / 7990 | 1298.5 / 1984.1 |
| Direct, PC | 0/2 | 2/2 | 2191 / 5060 | 1350.6 / 2049.8 |
| Disk, PC | 2/2 | 1/2 | 4926 / 3059 | 1530.8 / 2197.3 |

The first six restricted jobs passed. Runs seven and eight stopped
short. In the paired disk case the minimum fell. The worst submission
time increased in all four comparisons. This measures the placement
command through its return, including SSH and excluding later inspection.
The [comparison](comparison.json) rejects promotion. Keep the ordinary
launcher unchanged. Both series and the comparison recorded Make exit 2.

The replay binds each trial to the mode, distinct manager IDs, console
markers, recorded status, replies, submission and inspection. Short
failures must retain their own request and interval. Samples must
describe the same TCG thread and monotonic counters within the outer
placement samples. The final reader requires exactly 117 and 156 bytes
at the two observation points. Older period archives are also replayed.
These checks assume trusted records. The two series did not run
simultaneously. No thermal, frequency or background workload control
was imposed. There was no physical boot or disk write.

The [first host run](host-first.gz) failed the repository policy check
on the 16 uncompressed console transcripts. The archives now use the
existing bounded gzip reader. Replaying a Git archive reproduced the
comparison and expected refusal. The [final management suite](final-management.gz)
passed 69 with 92 ignored, including the replay, reversed samples,
incorrect thread ID, early frame and nonmonotonic counters. The
[final host run](final-host.gz) passed including policy and 754 xtask
library tests with 214 ignored. Commands were

    cargo test --locked --offline -p xtask --test management
    taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
