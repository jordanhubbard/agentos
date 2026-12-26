# Pool execution through six agentOS virtual machine monitors

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance](criteria.txt) · [Test procedure](../../../../tools/cm5-pool/README.md#six-guest-workers-behind-six-agentos-vmms)

## Four consecutive scenarios

One [Make run](sequence.log.gz) passed all four cases with 64-lane
software shader groups and Mesa nopt. [Offline replay](sequence-replay.log.gz)
also passed all three tests using the archived records below.

| Coordinator | Verified result | Slot 2 interruption |
| --- | --- | --- |
| [Stencil](six/6.log.gz) | Six steps of 32,771 points | None |
| [Stencil loss](six-cut/6.log.gz) | Final sum 4,031,247 | 2,752 bytes discarded at step five, one retry |
| [Mandelbrot](six-vulkan/6.log.gz) | 196,608 pixels, four shader tiles per worker | None |
| [Mandelbrot loss](six-vulkan-cut/6.log.gz) | All 196,608 pixels matched | 16,404 bytes discarded, one retry |

First shader readiness checks through process cleanup ranged from
10,078 to 11,622 guest ms in the ordinary case and 7,930 to 8,451
in the loss case. Timing varies under TCG. The original 15-second
exit deadline still applies. Earlier trials below document misses.
The retries recompute deterministic tiles. This protocol provides no
exactly-once guarantee for arbitrary external effects.

## System under test

One Linux host ran seven QEMU 10.2.1 TCG processes per case. Each
worker had a separate Cortex-A57 Arm virt board, 2 GiB RAM, seL4
and an Ubuntu guest with one vCPU. The 26.04 Arm kernel and generated
DTB are pinned in the worker profiles. Clang 23 and the release
2.3.1-agentos-e60776ac-cr2 SDK built the boards. GCC 15 built init and
the guest program. Each syscall and device access remains local to its
board. The coordinator runs directly in AArch64 Linux on an emulated
Cortex-A76. It trusts the host provisioning, test CA and guest clocks.
The launcher and the management console reader have privileged access.

    coordinator Linux
      | six independent mutually authenticated TCP streams
      | separate QEMU socket pairs, one subnet per slot
      +--> net_pd --> net_virt --> VMM virtio-net --> worker Linux
      +--> five more independent agentOS boards

The guest profiles retain SHA-256 for each initramfs but no signing
keys. They refer to disposable paths. Rebuild fresh images with the
Make target. Never use these test credentials or development signing
keys in a deployment. The board logs and management transcripts are
trusted test evidence. They cannot authenticate a hostile kernel.
No physical GPU, PI firmware, DMA, shared-memory or live migration
qualification follows from a successful distributed job.

## Startup failures

1. Launching the pool as soon as QEMU created the sockets exhausted
   the [coordinator's admission window](start-1-6.log.gz) during guest
   startup. [Slot 2](start-1-2.log.gz) reached link configuration.
2. Waiting for every guest console allowed an early worker to
   [fail its connect](start-2-2.log.gz) before the
   [server](start-2-6.log.gz) was ready.
3. A per-link TCP rendezvous before admission allowed
   [all six workers to contribute](start-3-6.log.gz). The final version
   performs this check in a separate child. Its 90-second alarm can
   terminate the child even though Linux PID 1 has special signal
   handling. The pool's admission and execution timeouts are unchanged.

## Load and deadlines

Run the suites separately. On this shared i9-14900KF, the first
six-board Vulkan trial used logical CPUs 16–31 while the legacy
single-VMM suite ran on CPUs 0–7 and the OS gate on CPUs 8–15.
[Worker 0](slow-0.log.gz) expired a probe at 15,139 ms and
[worker 2](slow-2.log.gz) at 15,224 ms. The [coordinator](slow-6.log.gz)
refused admission. In the concurrent mixed loss case the
[worker](parallel-2.log.gz) reached 15,169 ms and its
[coordinator](parallel-6.log.gz) also failed to admit the pool.
No results from those attempts qualify. The first mixed ordinary case
passed. Avoid inferring a particular cause from affinity alone.

The six-board Vulkan rerun on CPUs 0–15 with no concurrent second
pool passed all 24 shader dispatches. The OS gate still shared some
CPUs. The [coordinator](initial/six-vulkan/6.log.gz) reported power down at
90.17 guest seconds. To accommodate boot, the rendezvous and a full
lost response timeout, the six-board launcher now allows 210 host
seconds for coordinator QEMU and 1,500 polls at 100 ms per board.
The first CPU cases and ordinary Vulkan case passed with the earlier
120 seconds and 900 polls. The readiness probe still has 15 seconds,
the pool still has 30 seconds for admission and the Vulkan fence has
10 seconds. These are correctness tests. No throughput or physical
latency conclusion follows.

## CPU checks

The [ordinary case](initial/six/6.log.gz) verified 32,771 points at every
step with all six contributors. During [loss](initial/six-cut/6.log.gz)
the coordinator saw 2,752 partial bytes including the header on
step five with 23 tiles complete. The [victim](initial/six-cut/2.log.gz)
had transmitted 2,732 of 5,464 payload bytes. After SIGKILL only
slot 0 repeated that range. Slot 2 earned no credit on steps five
and six. Both runs ended at the same checksum of 4,031,247.

## Software Vulkan and affinity

The [ordinary run](initial/six-vulkan/6.log.gz) matched all 196,608 pixels
including 44,979 at the iteration cap on both CPU and shader paths.
Each of the six VMM workers dispatched four shader tiles. The subsequent
cut trial with all QEMU processes sharing CPUs 0–15 failed **before**
the intended cut. [Slot 2](unpinned-cut-2.log.gz) expired its probe at
15,216 ms and the [coordinator](unpinned-cut-6.log.gz) refused the job.

The fixture now accepts separate host CPU lists for all seven machines.
A [six-entry list](missing-mask.log) and an [unknown scenario](typo.log)
fail during Make evaluation. Without a list the default remains inherited
affinity. Each board still has one vCPU and the same scheduling budget.
This placement experiment retained the same emulated device, SPIR-V,
probe length and application.

The [affinity readback](binding.log) matched the launch command.
With this placement [all six workers joined](initial/six-vulkan-cut/6.log.gz)
and the coordinator rejected a mismatched program and a wrong slot.
The [cut](initial/six-vulkan-cut/cut.json) occurred after slot 2 sent 16,384
of 32,768 payload bytes for the tile at offset 16,384. After discarding
16,404 partial bytes including the header, the coordinator credited
24 of 25 dispatches. Slot 0 supplied the only retry. Every pixel
matched. A single pass with affinity cannot establish a latency bound.

## Reproduction and evidence

Use [the pool setup](../../../../tools/cm5-pool/README.md#six-guest-workers-behind-six-agentos-vmms)
with a private SYSROOT and a pinned Arm GCC. The following CPU lists
describe this particular host. Map them to the available CPUs before
running elsewhere. Set CM5_ARM_CC explicitly for a relocated toolchain.
The x86 kernel and compiler overrides in the original mixed setup are
unnecessary for these four AArch64 cases.

    lab=$(mktemp -d)
    masks="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 10 1800 taskset -c 0-15 make -j6 qualification-cm5-six-vmm \
        CM5_QEMU_CPUS="$masks" CM5_ARM_SYSROOT="$SYSROOT" CM5_LAB="$lab"
    make test-cm5-six-receipts CM5_LAB="$lab" GUEST_OS=none
    make qualification-cm5-six-replay GUEST_OS=none

The earlier [suite log](final.log.gz) covers both successful CPU
scenarios and stops at a failed shader probe. [Vulkan](vk.log.gz)
and [Vulkan with board loss](pin.log.gz) passed via individual
`test-cm5-arm` runs with CM5_ARM_CASE set to six-vulkan and
six-vulkan-cut respectively. The cases in `initial/` are from those
separate runs. Only the last used the individual CPU masks above.

[Offline replay](replay.log.gz) matched 28 unique Linux boot IDs,
24 agentctl responses and their exact guest bytes, board stop state,
TLS join records, per-map credits, checksums and retry ranges.
The C checker independently matches shader dispatches to credits.
The Rust tests reject modified credits, cut status, loss reports,
checksum, duplicate joins, board records, retry data and console
responses. An [incomplete live run](incomplete.log.gz) was rejected.
The initial Rust build required a parenthesized stage expression in
the JSON macro. The first replay incorrectly required one total
refusal for both modes. It now requires the additional program refusal
in Vulkan mode and checks their order. [Host suite](host.log.gz)
and [three legacy CPU cases](existing.log.gz) passed. The
[first mixed Vulkan regression](oldvk.log.gz) includes the concurrent
probe expiration.

## OS gate

[make gate](gate.log.gz) passed with 47 QEMU PASS records, 27 on
Arm virt, 10 on RV64 virt and 10 on generic x86-64. To reproduce the
tested tree apply [this patch](gate.patch.gz) with git apply to
096360c2 and run `taskset -c 8-15 make gate` in a separate checkout.
The gate preceded the Mesa environment change, the optional
host affinity, outer watchdog changes, scenario validation and replay
additions. The gate checks the underlying OS separately. It does not
boot the six-worker topology.

## Repeatability and shader dispatch

On the [second legacy run](legacy.log.gz) ordinary and worker loss
passed. The [board](legacy-cut-2.log.gz) expired the shader check
at 15,603 ms before the requested cut and [admission](legacy-cut-6.log.gz)
failed. Optional host placement now also covers the mixed topology.

A [single-command repetition](sequence-before.log.gz) with the seven
disjoint CPU lists again completed both CPU cases. During Vulkan
admission, [worker 0](sequence-before-0.log.gz) reached 15,135 ms and
[worker 2](sequence-before-2.log.gz) 15,238 ms. The
[coordinator](sequence-before-6.log.gz) stopped. Affinity alone was
insufficient. See [the next experiment](groups.criteria).

The original archived cases above used one invocation per workgroup.

The 64-lane variant alone also expired
[slot 0](grouped-0.log.gz) at 15,264 ms and
[slot 2](grouped-2.log.gz) at 15,252 ms.
[Admission](grouped-6.log.gz) correctly failed.

The next build retained the 64-lane mapping and requested the
[Mesa nopt option](mesa-options.log) to reduce LLVM compilation work
per disposable process. It [passed](nopt.log.gz). All six initial
probes took 11,446–12,971 guest milliseconds through reap.
[Slot 0](probe/0.log.gz) then repeated the full check after its wrong
slot rejection and took 4,263 ms. The [coordinator](probe/6.log.gz)
verified both maps. Different ambient load and startup costs preclude
attributing the improvement to one setting. The [host TLS regression](host-network.log.gz)
passed 32 cases, including bad shader outputs, with the default
single-lane program. Both generated shader sizes passed spirv-val.

## Mixed and direct-boot regressions

The [mixed suite](six-legacyg.log.gz) passed ordinary execution,
worker loss and whole-board loss. In the last case the
[coordinator](six-legacyg/sel4-vulkan-board-loss/6.log.gz) discarded
16,404 partial bytes and retried once. In the fourth case the
[worker](six-legacyg/sel4-vulkan-late/2.log.gz) expired readiness at
15,375 ms. Admission ended before the remaining workers launched,
hence the missing 0.log. A [separate repeat](six-late2.log.gz) of
that case passed. The [probe](six-late2/sel4-vulkan-late/2.log.gz)
took 14,959 ms through reap. The intentionally delayed tile expired
at 15,068 ms and was discarded. The checker matched 24 credits to
25 dispatches. The mixed guest startup remains sensitive to host load.

Use the same toolchain with the x86 kernel and taskset -c 0-31.
For qualification-cm5-sel4-vulkan use CM5_QEMU_CPUS set to
`0,1,16-17 2,3,18-19 8,9 6,7,20-21 4,5,22-23 10,11,24-25 12-15`.
For the test-cm5-arm CM5_ARM_CASE=sel4-vulkan-late repeat exchange
8,9 and 10,11 in those lists.

With slot 2 set to 8,9,26-27 and other masks as in the first
mixed suite, both [qualification-cm5-arm-vulkan](six-armg.log.gz)
and [qualification-cm5-mixed-vulkan](six-mixedg.log.gz) passed
ordinary and loss cases. The final [make test-host](host6.log.gz)
also passed.
