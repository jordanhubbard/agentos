# Reconciling CM5 retirement

[Criteria](criteria.txt) · [Operator procedure](../../../../tools/cm5-pool/README.md#lost-retirement-reply) · [Versions](versions) · [Issue 516](https://github.com/jordanhubbard/agentos/issues/516)

The [previous CLI](before.gz) rejected the new operation. A repeated
retirement can fail even when the original succeeded. The new inspection
reads both branches of a single etcd transaction and requires SUCCESS
for the exact job ID, matching fence and absence of all 14 holds and
grants. The CLI checks trusted etcdctl 3.5.16 output byte for byte.
The output contains no nonce or query digest. A saved response cannot
prove freshness or which transaction was submitted.

## Reproduce

Use the [fleet prerequisites](../../dec31/cm5-atomic/#reproduce).
Run serially on Linux with KVM. Keep the lab credentials private.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    for mode in restart-eight confirm confirm-lists; do
        lab=$(mktemp -d)
        /usr/bin/timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
            "qualification-cm5-fleet-$mode" CM5_LAB="$lab"
    done
    make GUEST_OS=none test-cm5-reserve
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Observations

The [initial harness compile](live.gz) failed on the temporary name
borrow. Giving the closure argument an explicit lifetime via an
annotated string reference fixed the build.

The [eighth handoff](eight/quorum.gz) ran six mixed Arm64 and x86-64
QEMU Linux workers with software Vulkan and three private TLS voters.
The harness withheld the retirement verdict from its decision path,
keeping [stdout](eight/retire-resumed.log) for audit. This simulates
loss at the caller, without dropping packets. A fresh issuer inspection
failed before retirement and succeeded afterward. Replay was denied,
14 starts remained and no holds survived. The disposable root fixture
then injected board, tenant and grant reuse separately. Each inspection
returned FAILURE **with the same retired value**. Restoration recovered
SUCCESS. Full prefix values matched before and after each inspection.

This tests a trusted issuer and a fixture fencer. The transaction does
not verify start history, hardware exclusion, real CM5 devices, seL4
authority, DMA or physical GPU execution. No target image changed.

The [ordinary reservation](basic/quorum.gz) passed through voter
recovery, retirement and inspection. The separate [confirm control](basic.gz)
passed without this issuer. The [CLI fixture test](cli.gz) initially
reused a temporary file between scenarios. Separate paths fixed that
test. [All ten CLI tests](final.gz) passed, including byte comparison
to both live queries, conflicting replies and malformed files.
The [host regression](regression.gz) passed with 729 xtask tests and
205 ignored. The earlier [host run](host.gz) also passed.
