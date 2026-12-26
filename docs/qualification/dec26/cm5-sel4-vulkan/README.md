# A software Vulkan worker under the agentOS VMM

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance](criteria.txt) · [Harness](../../../../mk/qualification.mk) ·
[Dispatch checker](../../../../tools/cm5-pool/test_dispatch.c)

## What runs where

The [ElixirSSI comparison](../cm5-elixirssi/) suggested exposing one
ordered result and placing independent pieces behind that interface.
This experiment compares a CPU map and a Vulkan map over the same
512 × 384 Mandelbrot field. The x86-64 coordinator checks every pixel
against a local calculation, including 44,979 at the iteration cap.
It transfers 24 tiles of 8,192 words per map. Mesa lavapipe executes
the shader in software. These timings cannot predict VideoCore speed.

Slot 2 is [Ubuntu on seL4](../cm5-sel4/) with one Cortex-A57 vCPU
and 512 MiB inside a 2 GiB Arm virt machine. The other six machines
use four vCPUs and 1 GiB each under QEMU TCG. Slots 0 and 4 boot
Arm Linux directly. Slots 1, 3, 5 and the coordinator boot x86-64
Linux directly. Each worker has a private link to the coordinator.
The agentOS board uses net_pd, net_virt and the VMM's virtio device.
The test retrieves slot 2's console from the management socket before
terminating its QEMU process. This trusts the test host and guest logs.

The [DTB comparison](dtb.txt) records why the larger image has a
different pin. Keep the CPU fixture's 16 MiB archive and boot arguments.
For Mesa and LLVM, compress with gzip -n -1, check size before padding
to 80 MiB and set rootfstype=ramfs. Pin the resulting DTB with initrd
end 0x55000000. Each build separately hashes its disposable initrd.
The image contains private keys. Never publish it or reuse its test CA.

## Reproduction

Follow [mixed guest setup](../cm5-mixed/README.md#reproduction) for
the driver packages, compilers, kernel pins and Bash args array, and
[agentOS setup](../cm5-sel4/README.md#reproduce) for the SDK, profile
cache and tools. Use GNU Make 4.3 or newer for grouped archive outputs.
Run suites separately on an idle host. Keep the 15 second probe limit.

    make -j5 qualification-cm5-sel4-vulkan "${args[@]}"
    make -j5 qualification-cm5-sel4 "${args[@]}"
    make -j5 qualification-cm5-arm-vulkan "${args[@]}"
    make -j5 qualification-cm5-mixed-vulkan "${args[@]}"
    make qualification-cm5-dispatch-replay GUEST_OS=none CM5_LAB="$(mktemp -d)"

## Development failures

* [First build](first.log.gz) lost libsddf_util_debug.a during ranlib.
  Two archive targets invoked the same recipe concurrently. Group them.
* [Larger image](group.log.gz) reached the VMM. The [console](panic.log.gz)
  showed an initramfs unpack write failure and missing init. Ramfs
  allowed the same guest memory budget to boot.
* [Late join](ramfs/) missed initial admission. Start the coordinator
  after VMM console delivery. The [first complete run](wait/) passed.
* [Concurrent startup](cut/) expired a probe. Hold the five direct
  workers until slot 2 joins. Even with staging, one [loaded run](suite/)
  failed during the probe deadline race in collect_tile. It printed
  shader readiness but failed the required SIGKILL status check, never
  joined and got no credit. Missing 0.log follows from withholding
  those launches. Loaded hosts can still fail admission.
* [Earlier board loss](board/) and [CPU smoke](cpu/) precede the final
  dispatch checker. All [three CPU cases](cpusuite/) completed.

## Checking the receipts

The [checker](../../../../tools/cm5-pool/test_dispatch.c) matches the
six serial captures to map 2 in 6.log. The first tile on each worker
must match its slot. All 24 first attempts must appear exactly once.
A retry belongs to slot 0, and only the interrupted tile can have a
second attempt. An interrupted dispatch earns no credit. The host
checks each worker's count separately and checks the final field.
These checks can detect bogus accounting even when the image is correct.
They cannot establish exactly-once execution.

The [all-Arm comparison](direct-arm/) passed with and without loss.
In the [mixed seL4 case with x86 loss](verified/arm/sel4-vulkan-loss/),
slot 1 cut the response at byte 16,384 of a 32,768 byte payload.
The coordinator discarded 16,404 bytes including framing. Slot 0
retried offset 8,192 on Arm. Credits were 7, 0, 1, 5, 6 and 5.
The [intact case](verified/arm/sel4-vulkan/) credited 5, 4, 1, 5, 5
and 4 tiles. The uneven split is evidence of dynamic assignment,
without enough samples to estimate a speedup.

For [board loss](verified/arm/sel4-vulkan-board-loss/) the coordinator
had 23 complete replies and 16,404 bytes of the last response. The
harness read the held worker's console and killed that board only
(SIGKILL, status 137). Slot 0 retried offset 16,384. Credits were
6, 4, 0, 4, 5 and 5. Both failure runs recorded 25 compute dispatches,
24 credited tiles and zero pixel errors. The [direct mixed cases](direct-mixed/)
also passed. The [replay](replay.log.gz) accepted all three seL4
captures and rejected four separate changes to credit, dispatch,
probe length and retry offset. Its expected negative diagnostics are
part of the test. Replay cannot replace live boots.

[Host regressions](host.log.gz) passed with the live SDL helper,
including 546 passing and 19 ignored tests in the main xtask suite.
The host run preceded addition of the stand-alone replay Make target.
No CM5, VideoCore, physical Gigabit link, GPU isolation, shared memory
across machines, arbitrary process migration or VM transfer was tested.

The [parallel regression gate](gate.log.gz) ran on 7975cd45 with
the serial driver, contract and host regression changes, before the
later serial fixture, trace replay and this pool patch. It passed 27
Arm virt, 10 generic x86-64 and 10 RISC-V virt checks, ending with
two-guest VNET routing and durable reconciliation. Reproduce with
`make gate QEMU_TEST_TIMEOUT=300` and a built RemoteOS SDL helper.
The later grouped archive build was exercised by the live pool suites.
