# Mixed x86-64 and AArch64 pool

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[CPU criteria](criteria.txt) · [Worker admission](../../../../tools/cm5-pool/network.c) ·
[Operator contract](../../../../tools/cm5-pool/README.md#mixing-x86-64-and-aarch64-workers)

## Topology and acceptance

One x86-64 Linux host runs seven QEMU 10.2.1 machines under TCG.
The coordinator and workers 1, 3 and 5 use q35, CPU max and virtio-net-pci.
Workers 0, 2 and 4 use Arm virt, Cortex-A76 and virtio-net-device.
Each guest has four vCPUs, a separate Ubuntu kernel and a private
initramfs. Each worker connects to its own coordinator NIC over a
QEMU Unix socket and mutually authenticated TCP. No external bridge
or host networking changes. The test uses 512 MiB per guest for the
CPU suite and 1 GiB for Vulkan.

The coordinator checks the reported executable against one approved
SHA-256 digest per slot. The default remains exact identity with the
coordinator executable. The channel, slot, compute mode, shader and
protocol checks remain in force. Each guest logs its Linux architecture
and boot ID. Each case must reject worker zero using a modified copy
of its executable with one byte appended, then reject that worker's
attempt to join as worker five. Vulkan also requires rejection of a
worker without the provisioned shader. All six legitimate workers must
complete work before the fault.

The [CPU suite](mixed/6.log.gz) checks every point through six dependent
steps using the [stencil](../../../../tools/cm5-pool/stencil.c). The
[Vulkan suite](mixed-vulkan/6.log.gz) checks both CPU and compute maps
against the same Q12 [Mandelbrot reference](../../../../tools/cm5-pool/mandelbrot.c).
Require exactly 24 original dispatches, one per tile. For the power-off
test require a single additional dispatch on Arm worker 0 for the exact
range interrupted during reply from x86 worker 1. All result checks
must pass without weakening the 30-second tile deadline.

## Reproduction

Follow the [Arm sysroot preparation](../../dec25/cm5-arm/README.md#reproduce)
and [Vulkan setup](../cm5-arm-vulkan/README.md#reproduction) through
extraction of the driver packages. Keep the same Bash session with
work and repo defined. Also install QEMU system x86, GCC with OpenMP,
and native x86-64 OpenSSL and Vulkan development libraries.
The x86 guests use the build host's Ubuntu 26.04 dynamic libraries.
Tested with Mesa 26.2.4, LLVM 22.1.2 and libz3 4.13.3 on x86-64,
and Mesa 26.0.3 and LLVM 21 on Arm. The Makefile lists the loader
and ICD dependencies. Update CM5_X86_LIB, CM5_X86_ICD and CM5_X86_MESA
for a different layout and requalify before use.

    cd "$work"
    mkdir x86
    (cd x86 && apt-get download linux-image-7.0.0-14-generic && dpkg-deb -x linux-image*.deb .)
    sha256sum -c "$repo/docs/qualification/dec26/cm5-mixed/kernel.sha256"
    cd "$repo"
    export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu"
    args=(CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$work/results"
          CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
          CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
    make qualification-cm5-mixed "${args[@]}"
    make qualification-cm5-mixed-vulkan "${args[@]}"
    make qualification-cm5-arm "${args[@]}"
    make qualification-cm5-arm-vulkan "${args[@]}"
    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-network
    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-network CM5_NET_CC='gcc -std=c11 -O2 -Wall -Wextra -Werror -fopenmp -fsanitize=undefined -fno-sanitize-recover=all'
    make test-host

Both kernel hashes are checked before launching the mixed cases.
Inspect the case subdirectories under $work/results/arm. The archive
stores receipts and hashes only. The test removes disposable private
keys and initramfs files on exit. Each participant trusts its guest
kernel, local operator, executable and dynamic libraries. Digest
reports from compromised workers can be forged. QEMU guest loss
exercises pure recomputation. These tests do not qualify x86-to-Arm
VM migration, physical Ryzen or CM5 deployment, hardware GPU execution,
seL4 isolation, DMA containment or resistance to malicious workers.

## Results

| Run | Evidence | Observed result |
|---|---|---|
| CPU | [Normal](mixed/6.log.gz) | Six steps, 196,626 values checked, final sum 4,031,247 |
| CPU loss | [Power-off](mixed-loss/6.log.gz) | Discarded 2,752 bytes and retried once on step five. Five workers completed step six with the same sum. |
| Vulkan | [Normal](mixed-vulkan/6.log.gz) | All six workers contributed to each pass, 196,608 points verified per pass, 24 compute dispatches. |
| Vulkan loss | [Coordinator](mixed-vulkan-loss/6.log.gz) | Discarded 16,404 bytes after 23 completed tiles. Both passes matched every point, 25 compute dispatches including the retry. |

The [x86-64 worker](mixed-vulkan-loss/1.log.gz) completed the first
dispatch at offset 8,192, modified the first result word in the test
hook, sent half the payload and powered down. The [AArch64 worker](mixed-vulkan-loss/0.log.gz)
completed attempt one for those exact 8,192 points. Both drivers used
the same SPIR-V. The [dispatch list](mixed-vulkan-loss/dispatch.log)
is grouped by worker and does not represent global time order.
Coordinator power-down occurred at 14.34 and 41.15 guest seconds in
the ordinary and interrupted Vulkan runs respectively. This includes
boot and overlaps other emulators. It is not a downtime measurement.

[CPU build log](mfinal.log.gz) and [Vulkan build log](mvfinal.log.gz).
Each case directory includes executable hashes and the exact slot policy.
The optional file must be present when configured, with six LF-terminated
lowercase digests. The network suite rejected [missing](malformed-absent.log.gz),
[short](malformed-short.log.gz), [long](malformed-long.log.gz) and
[nonhex](malformed-nonhex.log.gz) files before opening a listener.
The [changed policy test](repinned-root.log.gz) rejected a binary
authorized for a different slot. After six valid registrations it
refused to reuse a checkpoint created with the original policy.

The initial [ordinary](buffered-slot.log.gz) and [UBSan](buffered-slot-san.log.gz)
host network logs contained eight copies of one malformed-manifest verdict
because seven forked children flushed inherited stdout before exec.
Those copies are not additional tests. The harness now sets stdout
unbuffered before forking. The earlier [host regression](host-before.log.gz)
is retained for comparison.

The corrected [ordinary](clean-slot.log.gz) and [UBSan](clean-slot-san.log.gz)
runs each emitted exactly 16 distinct successful scenarios. No sanitizer
diagnostics were found. The homogeneous [Arm CPU](arm-reg.log.gz) and
[Arm Vulkan](arm-vk-reg.log.gz) regressions passed both normal and
loss cases. The [host suite](host-clean.log.gz) passed in a local build
copy with the optional RemoteOS SDL binary absent and its check skipped.
