# Arm UART polling and progress validation

[Criteria](criteria.txt) · [Repeat criteria](repeat-criteria.txt) · [Base](base) · [Versions and hashes](versions) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

## Decision

Keep the stock schedule. To test whether more frequent polling would
reduce the end-to-end submission delay seen in the [fixed manager
trial](../arm-fixed-manager/), the [private image](uart.system) halves
the periods of the UART driver, virtualizer and controller from 10 to
5 ms. Their budgets fall from 500/500/1000 to 250/250/500 microseconds.
These three changes are one treatment. The [stock image](stock.system)
uses the same worker budgets. [Build](build.gz) checked every user ELF,
CNode details and image hashes. The existing [half](half.gz) and
[burst](burst.gz) profiles rebuilt with their original pins.

Each job boots a fresh x86 KVM Linux manager and AArch64 QEMU virt
Microkit 2.3.1 debug target. The target uses a direct loader. Both
arms inherit the same CPU list. The elapsed time spans the placement
command including SSH and host sampling. The fourth reply count
determines the 4096 floor. The change since reply three must also
be positive. It measures progress between replies, not a normalized
rate or total CPU time.

## Reader checks

The old success helper accepted an [empty exchange](short-frame.gz)
when called directly with a valid placement record. The outer scenarios
checked lengths or sliced six frames first. This finding concerns the
test helper. No false live acceptance was demonstrated.
The [shared decoder](../../../../xtask/tests/management/arm_frames.rs)
now checks all six replies for both success and short evidence, including
length, framing, checksum, monotone worker and denial counters, idle
peer, positive progress and stable STOP. The success path still checks
the placement receipt. Short evidence still requires a count below
4096. The independent [manager](../../../../tools/management/node.c)
is unchanged.

The [first mutation test](regress.gz) incorrectly assumed zero in
reply three must be a regression. When reply two is zero this is legal.
The corrected test lowers reply five below the observed fourth count
and repairs the checksum. [Management tests](final.gz) passed 77 with
94 ignored. [Host checks](host.gz) passed including 755 xtask tests
with 215 ignored. The initial series preceded decoder consolidation.
The new decoder replays those captures and was used for the repeat.

## Reproduce

Use the [SDK and management prerequisites](../arm-progress-half/).
Run in private scratch on a host with the named CPUs and KVM access.
The screen exits nonzero for a missed criterion. Inspect all trial
statuses and require a complete screen.json before drawing conclusions.

    set -eu
    umask 077
    export ARM_INPUTS MGMT_DEPS MGMT_PROFILE=compact TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    lab=$(mktemp -d)
    export ARM_PERIOD_OUT="$lab/images"
    make GUEST_OS=none arm-progress-uart-images
    for run in live repeat; do
        export MGMT_RESULT="$lab/$run"
        rc=0
        taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none test-arm-progress-uart || rc=$?
        echo "$rc"
        jq . "$MGMT_RESULT/screen.json"
    done
    cargo test --locked --offline -p xtask --test management
    mkdir "$lab/scratch"
    taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$lab/scratch"

## Observations

| Run | Schedule | Passed | Minimum fourth count | Minimum increase | Worst submission ms |
|---|---|---:|---:|---:|---:|
| [Initial](live/screen.json) | Stock | 4/4 | 7871 | 7465 | 1064.839361 |
| Initial | UART | 2/4 | 3385 | 3352 | 1133.402595 |
| [Repeat](repeat/screen.json) | Stock | 4/4 | 5950 | 5868 | 1217.585520 |
| Repeat | UART | 4/4 | 7745 | 7340 | 1070.585148 |

The [initial comparison](live.gz) failed all three conditions. The
[fifth](live/5-uart/result.json) and [eighth](live/8-uart/result.json)
jobs retained their refusals. The [repeat](repeat.gz) met all three
conditions. The [final replay](replay.gz) checks both outcomes and
16 distinct manager IDs. Each trial retains the raw six replies,
launch and submission evidence, inspection or refusal, console and
test log. The shared host also ran other work including host checks.
These small series do not isolate host load, scheduling or transport
cost. The repeat cannot erase the two misses. Neither result qualifies
an installed PC/Pi pair, a physical UART or native device isolation.
