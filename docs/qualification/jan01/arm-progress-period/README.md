# Arm admission timing under QEMU

[First criteria](criteria.txt) · [Second criteria](release-criteria.txt) · [Environment](environment.txt) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The [saved pair](../saved-arm-submission/) sometimes failed the 4096
minimum after the full 500 ms manager wait. These screens use a single
Arm virt target and a fresh Linux management VM per trial. QEMU directly
loads the pinned Microkit image. They omit the PC, U-Boot and disk. The
manager submits arm-progress via SSH. The six control replies must match
the job receipt and inspection, including stop and unchanged final state.
A rejected short run counts as a failure even when inspection successfully
recovers its reason. The host elapsed time brackets the original placement
command, including SSH. It excludes subsequent inspection. CPU samples
cover the TCG thread over that bracket, not just the manager wait.

The [stock system](stock.system) gives the first worker 2000 µs every
10000 µs. The [burst variant](burst.system) changes only that context to
5000 µs every 25000 µs. Both reserve 20%. The worker publishes progress
after each refused IPC to its own passive service. The [image checks](images.sha256)
compare all user ELF files between the two debug builds, the complete
CNode section across all three builds and separate payload pins. This is
a build comparison, not a proof of isolation.

The [first series](burst/screen.json) waits for the existing debug
console readiness message in both arms. Stock passed 4/4, burst 1/4.
Minimum final counts were 4703 and 1738, respectively. Maximum submission
times were 1152.031144 and 1311.022970 ms. Keep the original schedule.

The second series uses the original schedule throughout. The Microkit
2.3.1 release build lacks kernel printing. Both arms therefore wait one
second before submission. Neither a delay nor an empty console proves
readiness. This comparison changes the kernel and linked user components
together. Do not pool its debug samples with the first series.

[Second series](release/screen.json) passed all eight jobs. The minimum
final counter rose from 5110 to 6926, but maximum submission time rose
from 1212.022488 to 1236.924215 ms. This misses the predeclared
no-increase condition by 24.901727 ms. A maximum of four observations
is sensitive to individual delays. Neither screen supports promotion.
The single-target results cannot explain the paired misses. CPU affinity
does not reserve host resources.

## Reproduce

Use the Linux KVM host prerequisites for the [short run](../arm-short/)
with MGMT_DEPS set. Point ARM_INPUTS to the directory containing
the [pinned SDK archive](../../../../boards/rpi5/inputs.sha256).
No installed disk, PC image or physical device is needed. Use fresh
private paths on a filesystem with space for the extracted SDK. The
build recipes use a trusted working directory. The release recipe
changes only the SDK configuration in a private copy of the admission
Makefile. It reuses the stock system description.

    set -eu
    umask 077
    export MGMT_DEPS ARM_INPUTS TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    lab=$(mktemp -d)
    export ARM_PERIOD_OUT="$lab/images"
    make GUEST_OS=none arm-progress-images
    make GUEST_OS=none arm-progress-release-image
    pins="$PWD/docs/qualification/jan01/arm-progress-period/images.sha256"
    (cd "$ARM_PERIOD_OUT"; sha256sum --strict -c "$pins")
    for candidate in period release; do
        rc=0
        MGMT_RESULT="$lab/$candidate" taskset -c 16-23 make GUEST_OS=none "test-arm-progress-$candidate" || rc=$?
        echo "$candidate Make exit $rc"
        cat "$lab/$candidate/screen.json"
    done
    cargo test --locked --offline -p xtask --test management
    make -j4 GUEST_OS=none test-host

Each trial directory includes control.tx and the placement evidence.
The sibling .rc is the Cargo test status. Each series exits nonzero
when its comparison misses. Missing or malformed evidence can prevent
screen.json from being created. Here both Make exits were 2. The raw
captures retain the original failures. Fixed request IDs are local to
fresh managers. The reader requires eight distinct manager identities.

The first series ran before adding the release branch. After collection
the reader was tightened to compare diagnostic identities, measured wait
and output lengths. The [management run](management.gz) passed 68 with
89 ignored, including recomputation of both archived reports, swapped
series rejection and a changed wire counter with repaired XOR. Replay
checks local consistency. It cannot authenticate a capture against its
owner or prove real board timing. No target code, standard launcher,
installation recipe or admission limit changed.

The [host regression](host.gz) passed, including 754 xtask library tests with 214 ignored.
