# Arm target CPU placement with fixed management CPUs

[Criteria](criteria.txt) · [Prior probe](../arm-progress-stores/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The earlier two series changed the manager and target together at
different times. This comparison holds the KVM Linux manager and
harness on 0,2,4,6 and interleaves the Arm emulator between sets of
four other cores on the [same host](cpus.txt). No plugin. The stock
debug Microkit payload, single Cortex-A57 TCG vCPU, 2000/10000 µs
worker, service authority, 500 ms wait, 4096 minimum, SSH placement and
inspection remain unchanged. Direct loader only. No installed media,
PC peer, physical board or administrative device operation.

The [reader](../../../../xtask/tests/management/period/fixed.rs)
checks every observed task's allowed list before and after the placement
and inspection path. Both snapshots need the leader of each process and
the actual TCG thread recorded by the submission wrapper. The boot ID
must match the launcher, command diagnostic and outcome. This includes
jobs refused as short. A missing observation invalidates the comparison.
This does not continuously monitor threads, reserve cores, record clock
frequency, or exclude competing host activity. The Arm mask includes
the emulator event loop as well as the vCPU. A change in behavior cannot
be assigned to one thread or hardware characteristic.

## Reproduce

Use the [management and SDK prerequisites](../arm-progress-half/)
and the recorded Linux CPU numbering. The dedicated test explicitly
sets affinity on its own Arm child processes outside the manager mask.
Only use on a host where all listed CPUs are available for testing.
Other targets retain their previous placement.

    set -eu
    umask 077
    export ARM_INPUTS MGMT_DEPS MGMT_PROFILE=compact CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    lab=$(mktemp -d)
    export ARM_PERIOD_OUT="$lab/images" MGMT_RESULT="$lab/live"
    make GUEST_OS=none arm-progress-images
    rc=0
    taskset -c 0,2,4,6 make GUEST_OS=none test-arm-fixed-manager || rc=$?
    echo "$rc"
    jq . "$MGMT_RESULT/screen.json"
    cargo test --locked --offline -p xtask --test management
    mkdir "$lab/scratch"
    taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$lab/scratch"

The series reused the pinned stock image built for the 5 ms comparison.
Both image recipes build that same stock control. Neither trial uses the
5 ms or 25 ms variant. See [versions](versions) for the actual digest.

## Decision

[Eight outcomes](live/screen.json) using the predeclared order.
The counts below are the fourth reply before STOP. Submission time
brackets the original placement command, including SSH and host
sampling, excluding the separate inspection. A short refusal retains
its original failed status after the lookup.

| Arm CPUs | Counts in launch order | Passes | Max submission ms |
|---|---|---:|---:|
| 16–19 | 4026, 5248, 3948, 3808 | 1/4 | 1131.566137 |
| 8,10,12,14 | 9091, 6116, 6570, 10061 | 4/4 | 1139.484179 |

The second set had a larger minimum count but missed the maximum
submission time requirement by 7,918,042 ns. The comparison exited 2.
No promotion. The largest submission on the first set ended in a
short refusal. The largest on the second set completed successfully.
These elapsed times alone cannot separate transport and guest delay.
All three failures preserved the six control replies, matching
submission and inspection errors and independent launch evidence.

The management regression passed 74 tests with 94 ignored. The new
replay recomputes the comparison and checks both CPU sets. It rejects
a swapped set, a changed or absent TCG thread mask, an altered harness
or process leader mask on either side, and a missing manager identity.
Host checks passed, including 754 focused xtask tests with 214 ignored.
