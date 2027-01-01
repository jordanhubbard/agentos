# Recover and retire at the CM5 issuer history limit

[Criteria](criteria.txt) · [Operator instructions](../../../../tools/cm5-pool/README.md#a-second-or-later-coordinator-loss) · [Tools](versions) · [Issue 516](https://github.com/jordanhubbard/agentos/issues/516)

Previously the operator had to edit every successive handoff request by
hand. The offline command `retry-unstarted EPOCH` accepts a committed
handoff on stdin. It carries the original allocation, revocation list,
checkpoint and every prior entry forward, recording zero worker and
coordinator starts for the predecessor. It validates the chain before
and after appending. No quorum access or fencing authority is granted
by this command. Only use it while the same authenticated list remains
current and every previous allocation is independently excluded.

## Reproduction

Use the [mixed fleet prerequisites](../../dec31/cm5-atomic/#reproduce).
On Linux with KVM, private loopback and separate /var/tmp and /dev/shm,
run serially because both scenarios claim the same job in the network
namespace. Keep test credential directories private.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    for mode in eight unstarted; do
        lab=$(mktemp -d)
        /usr/bin/timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
            "qualification-cm5-fleet-restart-$mode" CM5_LAB="$lab"
    done
    make GUEST_OS=none test-cm5-reserve
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Evidence

The [three-voter TLS run](quorum.gz) passed in 47.76 seconds. Its first
six Linux QEMU workers ran across x86-64 and Arm64. After the original
coordinator died, seven successive replacement allocations were committed
and inspected with no participant launched. At each step the stale fence,
invented starts, substituted checkpoint history, replay and previous
retirement attempts failed without changing the keyspace. The eighth
[transfer request](final/unstarted.json-8) required 63 start-key comparisons
across nine epochs. Its transaction and fresh inspection succeeded.
The issuer rejected a ninth locally before submission.

The [last coordinator](final/resume/coordinator.gz) and six new QEMU
workers restored 24 CPU tiles and 12 compute tiles and completed the
remaining 12. Both 196608-pixel maps verified with zero errors. All six
finish acknowledgments arrived. Retirement left 14 start records, zero
holds and no grants. Observed crash to coordinator exit was 25.5 seconds
including negative probes. This is cold recovery on one host with
software Vulkan. Physical exclusion, partitions between machines, native
seL4 admission, VideoCore and DMA containment remain outside this run.

[Command tests](cli.gz) rebuilt all seven successors, compared each
transfer and inspection transaction plus final retirement byte for byte
and required empty stdout on invalid requests. [Host tests](host.gz)
passed with 729 library tests and 205 ignored. The QEMU scenarios ran
separately. No seL4 kernel or target code changed.
The [two-transfer regression](prior-quorum.gz) passed in 42.29 seconds.
