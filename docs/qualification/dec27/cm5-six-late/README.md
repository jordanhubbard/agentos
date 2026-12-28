# Expired Vulkan result on six agentOS boards

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria and correction](criteria.txt) · [Versions](versions.txt)

The [fresh pair](pair.log.gz) passed. Six independent QEMU Arm virt
boards each ran seL4, an agentOS VMM and one Linux guest with the
35/15 guest and monitor budgets. A separate Arm Linux coordinator
used one private Ethernet link per worker. The two jobs used 14 distinct
boot IDs. Both jobs denied a wrong program and a wrong slot before
running the maps. Each verified 196,608 pixels with zero errors on
both the CPU and software Vulkan paths.

| Job | Compute dispatches | Credits by slot 0 through 5 | Retries |
|---|---:|---|---:|
| [Delayed observation](six-vulkan-late/6.log.gz) | 25 | 5, 5, 0, 5, 5, 4 | 1 |
| [Control](six-control/6.log.gz) | 24 | 4, 4, 4, 4, 4, 4 | 0 |

The [supervisor](../../../../tools/cm5-pool/launch.c) delayed observing
the child for map 2, offset 16,384, length 8,192. [Slot 2](six-vulkan-late/2.log.gz)
reaped a successful child after 15,045 ms and discarded the output.
The recorded time measures observation through reap. It cannot locate
the instant the shader finished. The [coordinator](../../../../tools/cm5-pool/network.c)
recorded the expiration and later credited [slot 0](six-vulkan-late/0.log.gz)
for attempt one after verification. The live target compared the pool
and shader binaries byte for byte. The [fault](six-vulkan-late/inputs.sha256)
and [control](six-control/inputs.sha256) init programs differ.

## Initial failure

The [pilot](pilot/build.log.gz) failed because the dispatch checker
required slot 0. [Slot 3](pilot/3.log.gz) actually executed the retry.
The [queue](../../../../tools/cm5-pool/queue.h) takes the expired slot
offline and enqueues the same tile for an available worker. The
[checker](../../../../tools/cm5-pool/test_dispatch.c) now accepts one
retry by another worker for expiry and keeps the original slot check
for forced loss. The [pilot result](pilot/result.json) stays failed.
Only its dispatch records are rechecked. The fresh pair adds explicit
test-only coordinator records for both retirement decisions.

The [Rust replay](../../../../xtask/tests/cm5_six.rs) checks worker
console bytes against agentctl, shutdown, schedules, membership, CPU
and compute results, the local discard and coordinator agreement with
the retrying slot. It rejects nine mutations including premature expiry,
an incorrect tile, an altered attempt, credit for slot 2 and a truncated
pixel count. The C checker reconciles all 24 ranges and per-worker credit.
These lab logs depend on a trusted host, coordinator and disposable CA.
Only pure work can safely repeat. The test does not establish physical
CM5 cluster performance, VideoCore execution, DMA isolation or native
GPU authority.

## Reproduction

Use the [cross compiler setup](../../dec26/cm5-input/#arm-guest-regression)
and [Arm software Vulkan prerequisites](../../../../tools/cm5-pool/README.md#six-guest-workers-behind-six-agentos-vmms).
Keep the lab private. Images and credentials stay out of Git.

    export CM5_LAB=$(mktemp -d)
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 20 1300 taskset -c 0-15 make -j6 qualification-cm5-six-late
    make GUEST_OS=none policy-check qualification-cm5-six-late-replay
    make GUEST_OS=none qualification-cm5-dispatch-replay qualification-cm5-probe-replay qualification-cm5-six-replay qualification-cm5-six-icd-replay qualification-cm5-six-integrity-replay
    cargo test --locked --offline -p xtask --test cm5_six
    make test-host BUILD_TMP_DIR="$(mktemp -d)"

[Replay and policy](replay.gz), [five historical suites](regfinal.gz),
[component tests](unitfinal.gz) and [host tests](host.gz) passed.
The capture-dependent Rust tests run through their named Make targets.

The [OS gate](gate.gz) passed 27 Arm, ten x86-64 and ten RISC-V QEMU
checks with the four-board SDK. Reproduce with the base lab environment.

    timeout -k 30 2000 taskset -c 0-15 make gate
