# Withdrawing a contributor before Arm Vulkan publication

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Versions](versions.txt) · [Live run](pair.gz)

The [host regression](../cm5-publication/) exercised the final check
over loopback. This pair exercised it across six independent QEMU Arm
virt boards running seL4, each with an agentOS VMM and an AArch64
Linux guest. A seventh Arm Linux guest coordinated the job over six
private Ethernet links with mutual TLS. Both runs used the experimental
35/15 worker schedule. Each worker used software Vulkan.

| Observation | [Withdrawal](six-publish-deny/6.log.gz) | [Control](six-publish-allow/6.log.gz) |
|---|---|---|
| CPU map | 196,608 verified pixels | 196,608 verified pixels |
| Compute tiles staged | 24, four per worker | 24, four per worker |
| Signed list 17 | Worker 2 revoked | Worker 2 retained |
| Compute publication | Denied, 196,608 sentinel words intact | 196,608 verified pixels, zero errors |
| Participants | All seven exited 2 | All seven exited 0 |

The [lab](../../../../mk/qualification.mk) generated disposable
certificates, checked the worker 2 leaf against both signed lists with
OpenSSL and put the replacement only in the coordinator initramfs.
It compared init, pool and shader byte for byte across the two runs.
See [withdrawal hashes](six-publish-deny/inputs.sha256) and
[control hashes](six-publish-allow/inputs.sha256). Each run rejected
a wrong program and a wrong slot before the first map.

The [coordinator](../../../../tools/cm5-pool/network.c) test hook
requires all tiles to be fresh with no retries. It replaces list 16
after the final compute result has been verified and retired. The
ordinary authorization path decides whether to publish. The CPU and
Vulkan images encode the same field, so the [application](../../../../tools/cm5-pool/mandelbrot.c)
fills the caller array with UINT32_MAX before submitting the compute
map. The exit handler reports success only if every word retains that
value on denial. Both hooks require CM5_ARM_PUBLISH.

The [reader](../../../../xtask/tests/cm5_six.rs) checked 14 distinct
boot IDs, worker console bytes against agentctl responses, network
activity, schedule receipts, worker shutdown, CPU verification, all
24 unique 8,192-word compute dispatches and the corresponding
per-worker counts before publication. It checks the terminal sequence
for each policy outcome and rejects eight mutations per job, including
an extra success record, altered credits and a missing sentinel check.
The control also passes the C dispatch checker. The [replays](replays.gz)
cover this pair and seven earlier scenarios. The [host revocation suite](revoke.gz)
passed 88 scenarios. The [Rust suite](tests.gz) passed 684 tests with
73 ignored. The [host suite](host.gz) passed.

## Reproduction

Use the [cross compiler setup](../../dec26/cm5-input/#arm-guest-regression)
and [Arm software Vulkan prerequisites](../../../../tools/cm5-pool/README.md#six-guest-workers-behind-six-agentos-vmms).
Use a private lab and keep keys and initramfs images out of the archive.

    export CM5_LAB=$(mktemp -d)
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 20 1300 taskset -c 0-15 make -j6 qualification-cm5-six-publish

Run offline checks from the repository root with the host tools on
PATH, Mesa lavapipe, the four-board SDK and the pinned SDL operator.

    for case in publish rotate integrity late icd sync crl deny
    do
      taskset -c 16-25 make GUEST_OS=none "qualification-cm5-six-$case-replay" CM5_LAB="$(mktemp -d)"
    done
    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json timeout -k 10 350 taskset -c 16-25 make GUEST_OS=none test-cm5-revoke CM5_LAB="$(mktemp -d)"
    cargo fmt -p xtask -- --check
    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"

The host, policy delivery, guest supervisors, coordinator and verifier
remain trusted. Replay checks captured logs and cannot authenticate
the host. List delivery to other workers, policy changes racing the
final copy, crash atomicity, physical CM5 performance, VideoCore access
and DMA isolation remain outside this test.

The [OS gate extract](gate.txt) records 27 Arm, ten x86-64 and ten
RISC-V passes including two-guest VNET reconciliation. Run in the
base environment without cross compiler overrides.

    timeout -k 30 2000 taskset -c 0-15 make gate
