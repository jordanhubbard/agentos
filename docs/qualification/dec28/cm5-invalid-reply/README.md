# Abort a hosted map on a damaged result

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Inputs](versions) · [Trust boundary](../../../TCB.md)

On one host three Arm virt TCG and three x86 q35 KVM Linux guests
use one-use starts with three etcd voters, signed policies, TLS and
software Vulkan. The test-only init sets the existing wrong-field fault
in Arm slot 2. After successful execution its supervisor flips the low
bit of word 8,191 before sending the tile.

The [original coordinator](baseline-coordinator.gz) rejected the
damaged result and exited. The [sender](baseline-arm2.gz) and five
other guests never logged exit before the [45-second deadline](baseline.gz).
The guest relay can leave TCP open. The [original checkpoint](baseline.files)
already excluded the bad range. To repeat the failure apply the decompressed
[lab patch](baseline.patch.gz) with git apply in a separate checkout of
the base and run the invalid-reply target below.

The [coordinator](../../../../tools/cm5-pool/network.c) now sends
best-effort TLS close notifications to all connected workers on detected
malformed completions. A sender claiming success may be waiting for its
next assignment. The [first run](fixed.gz), [repeat](repeat.gz) and
[stricter check](strict.gz) passed in 20.93, 20.06 and 19.76 seconds
of test time. In the stricter run [slot 2](strict-arm2.gz) recorded one
dispatch, one corruption and stream loss. All six exits were 2.
The [coordinator](strict-coordinator.gz) verified the CPU field of
196,608 pixels, rejected map 2 offset 16,384 attempt 0 and published
no compute field. The [checkpoint listing](strict.files) contains the
matching CPU range and other valid compute ranges. The damaged range
is absent. These tests do not establish physical GPU isolation, delivery
of a close through a failed network or revocation of a hostile worker.

## Reproduction

Follow the [mixed lab setup](../cm5-fleet-vulkan/#run). Use fresh
private directories. Guest credentials, disk contents and checkpoint
payloads stay private. The outer timeout covers compilation and launch.

    umask 077
    export TMPDIR=/var/tmp
    for case in fleet-invalid-reply fleet-device-loss fleet-vulkan fleet-cut network
    do
        timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none "qualification-cm5-$case" CM5_LAB="$(mktemp -d)" || exit 1
    done
    make test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo fmt -p xtask -- --check
    cargo test --locked --offline -p xtask --lib
    make GUEST_OS=none policy-check

The [normal job](normal.gz) credited 24 of 24 Vulkan dispatches.
[VM loss](cut.gz) discarded 16,404 partial bytes and credited 24 of
25 after one retry. Both maps verified in each job. The [driver fault](device.gz)
still terminated without publishing compute results. All 36 [network
cases](network.gz), [host tests](host.gz), [policy](policy.gz) and
[formatting](format) passed. The [library](final-lib.gz) passed 647
tests with 98 ignored. Mixed guest targets explicitly selected their
ignored tests. Some checks overlapped on this host. These durations
are diagnostic only.
