# Publishing verified maps in the hosted CM5 pool

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Input versions](versions.txt) ·
[Trust boundary](../../../TCB.md)

The [TLS coordinator](../../../../tools/cm5-pool/network.c) used to copy
each accepted tile into the caller's array. After the last acceptance a
new signed list could revoke a contributor and the coordinator could
still return success. [The original run](previous.log) published CPU
map one with a tile from every worker and detected the change only at
the next dispatch. The [test failed](before.gz) as intended.

The coordinator now stages the entire map in one private allocation.
After verification and checkpoint writes it checks its own validity,
the contributing members' retained chains and the configured revocation
policy before copying any output. [Restore](../../../../tools/cm5-pool/checkpoint.c)
uses the same allocation. Even one restored tile requires the entire
roster because the checkpoint lacks per-tile worker identity.

## Why contributor scope matters

An [initial revision](roster.patch.gz) required the entire roster on
every map. It passed [87 revocation cases](first-revoke.gz) and the
[first Arm pair](first-pair.gz) but [denied a valid retry](retry-denied.log)
in the [expiry suite](first-expiry.gz). Worker zero had expired before
supplying a result. With the final check the [retried map](paused-expiry-root.log)
credits only the five remaining workers and all nine maps verify.

To reproduce either failure, use separate clean checkouts at the first
line of [versions.txt](versions.txt). Apply the uncompressed
[probe patch](probe.patch.gz) for the original failure or the roster
patch for the retry failure with git apply. Run test-cm5-revoke or
test-cm5-expiry respectively, using separate private labs as below.

## Host results

The [test harness](../../../../tools/cm5-pool/test_revocation.h) uses
six loopback workers, mutual TLS, CPU and software Vulkan. The test
build can stop the coordinator after retirement and before publication.
On denial the process exit check requires every one of 24 caller words
to retain its sentinel. Earlier completed maps stay valid.

| Change at the stop | Observed result |
|---|---|
| Revoke worker zero on [CPU](crl-publish-cpu-root.log) or [compute](crl-publish-compute-root.log) | Pending map withheld |
| Revoke on [six restored tiles](crl-publish-cached-root.log) or [five restored and one fresh](crl-publish-partial-root.log) | Pending map withheld |
| [Valid refresh](crl-publish-refresh-root.log) followed by [older policy on restart](crl-publish-rollback-root.log) | Nine maps verified, rollback rejected |
| [Contributor certificate expires](publication-expiry-root.log) | Pending map withheld |

[Revocation](revoke.gz) passed 88 scenarios. [Expiry](expiry.gz) passed
six expiry cases plus a buffer control. [Job identity](final-test-cm5-jobs.gz),
[buffers](final-test-cm5-buffers.gz) and [deadlines](final-test-cm5-deadlines.gz)
passed 18, seven and three scenarios respectively.

The [network suite](final-qualification-cm5-network.gz) passed 32 cases,
[membership](final-test-cm5-members.gz) passed 12 and the [boot identity](final-test-cm5-same-boot.gz),
[timeout](final-test-cm5-timeouts.gz) and [request](final-test-cm5-requests.gz)
targets passed two each. The [quorum run](final-qualification-cm5-quorum.gz)
denied the minority, verified nine maps and restored nine on resume.

Use the [pool prerequisites](../../../../tools/cm5-pool/README.md).
Make the SPIR-V tools and etcd binaries available on PATH. The host
used Mesa lavapipe. Each lab contains disposable private keys.

    set -e
    umask 077
    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    for target in test-cm5-revoke test-cm5-expiry test-cm5-jobs \
      test-cm5-buffers test-cm5-deadlines qualification-cm5-network \
      qualification-cm5-quorum test-cm5-members test-cm5-same-boot \
      test-cm5-timeouts test-cm5-requests
    do
      timeout -k 10 350 taskset -c 16-25 make GUEST_OS=none "$target" CM5_LAB="$(mktemp -d)"
    done
    cargo fmt -p xtask -- --check
    make GUEST_OS=none policy-check
    cargo test --locked --offline -p xtask --test cm5_six
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"

[Host checks](host.gz) and [format, policy and Rust checks](checks.gz)
passed. The Rust invocation ran two tests and skipped 14 requiring
captures. The late pair has a separate replay below.

## Arm regression

The [fresh pair](finalpair.gz) ran six AArch64 QEMU virt boards with
seL4 and one Linux guest each, plus a separate Arm Linux coordinator
and six private links. In both jobs CPU and software Vulkan each checked
196,608 pixels with zero errors. In the [injected run](six-vulkan-late/6.log.gz)
slot two received zero compute credits. Slot three completed the one
retry at offset 16,384. The [control](six-control/6.log.gz) credited
four compute tiles to each worker without retries. The [replays](replay.gz)
checked this pair and the [prior captures](../../dec27/cm5-six-late/).

Use the [cross compiler setup](../../dec26/cm5-input/#arm-guest-regression)
with the four-board SDK and Arm software Vulkan dependencies. Run the
replays from the repository root. Only the live pair needs the Arm lab.

    export CM5_LAB=$(mktemp -d)
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 20 1300 taskset -c 0-15 make -j6 qualification-cm5-six-late
    make GUEST_OS=none qualification-cm5-six-late-replay CM5_LAB="$(mktemp -d)" \
      CM5_SIX_PROOF="$PWD/docs/qualification/dec28/cm5-publication" \
      CM5_REPLAY_CASES="six-vulkan-late six-control"
    make GUEST_OS=none qualification-cm5-six-late-replay CM5_LAB="$(mktemp -d)"

The revocation and expiry injections ran on the host. QEMU exercised
retry and normal completion. Physical CM5, VideoCore, native device
authority and DMA containment remain unqualified. The coordinator
trusts its verifier, clock and local policy delivery. A change after the
final check can race the synchronous copy. Callers must exclude concurrent
readers. Process failure can interrupt a copy and verified checkpoint
tiles may survive a denial. These checks provide no remote fencing.

## OS regression

The [gate extract](gate.txt) records 27 Arm, ten x86-64 and ten RISC-V
QEMU passes, including two-guest network reconciliation. Run from the
base SDK environment without the Arm cross compiler overrides.

    timeout -k 30 2000 taskset -c 0-15 make gate
