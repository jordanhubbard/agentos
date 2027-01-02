# Arm virt placement with a 5 ms worker period

[Criteria](criteria.txt) · [Earlier 25 ms comparison](../arm-progress-period/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

A larger worker burst missed three of four trials. This comparison
tests more frequent replenishment at the same 20% reservation. Only
first changes from 2000/10000 to 1000/5000 µs. The image recipe
compares all seven user ELFs and the CNode section, including both
endpoints of the private IPC service. See [hashes](images.sha256)
and the [system description](half.system). No image is installed.

Each trial starts a fresh KVM Linux manager and a single Arm virt TCG
vCPU. Both debug profiles require console readiness. The manager
receives the placement over SSH and holds its original progress
threshold and wait. Six UART replies and a separate inspection must
agree with each outcome. A short job stays failed. The launcher records
the checked private image digest, profile, manager and QEMU PID before
submission. This ties failed rows to their profile even without a job
receipt. Replay checks consistency under a trusted host account. This
is neither remote attestation nor protection from owner edits.

## Reproduction

Use the [management prerequisites](../arm-short/) and a directory
containing the pinned sdk.tar.gz. Choose an unused private work area.
The recorded affinity on this shared host does not reserve cores.

    set -eu
    umask 077
    export ARM_INPUTS MGMT_DEPS MGMT_PROFILE=compact TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    lab=$(mktemp -d)
    export ARM_PERIOD_OUT="$lab/images" MGMT_RESULT="$lab/live"
    make GUEST_OS=none arm-progress-half-images
    pins="$PWD/docs/qualification/jan01/arm-progress-half/images.sha256"
    (cd "$ARM_PERIOD_OUT"; sha256sum --strict -c "$pins")
    rc=0
    taskset -c 16-23 make GUEST_OS=none test-arm-progress-half || rc=$?
    echo "$rc"
    jq . "$MGMT_RESULT/screen.json"

The initial pin discovery build stopped at the placeholder checksum.
The fresh pinned build passed and its trial image matched the discovery
build byte for byte. The earlier stock/burst recipe also reproduced
its original pins. That separate build ran during the series on CPUs
0 and 2. Other shared host activity is uncontrolled.

## Verdict

Keep the stock configuration. [All eight rows](live/screen.json) use
different manager IDs. The 5 ms variant missed its four-pass condition
despite a higher observed minimum and lower worst-case submission time.
The comparison exited 2 as required. No paired or physical conclusion
follows from this single-target sample.

| Worker budget / period µs | Counts in trial order | Passes | Max submission ms |
|---|---|---:|---:|
| 2000 / 10000 | 4860, 3535, 3972, 4278 | 2/4 | 1579.447 |
| 1000 / 5000 | 3599, 4717, 5085, 4621 | 3/4 | 1065.448 |

Submission time includes SSH, excludes the separate inspection and is
not the manager's wait interval. In particular, the slowest stock
submission passed. Counts refer to the fourth reply, before STOP.
No assumption about the cause of the short intervals is required.

    cargo test --locked --offline -p xtask --test management
    mkdir "$lab/scratch"
    taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$lab/scratch"

Management passed 71 tests with 93 ignored. The new replay requires
the observed missed screen, detects changed PID, manager, profile or
digest on the failed second trial and refuses an absent launch record.
Legacy burst and release fixtures predate that record. Only those
profiles can still replay without it. Both older replays passed.
Host checks passed, including 754 focused xtask tests with 214 ignored. No production OS image or hardware claim changed.
