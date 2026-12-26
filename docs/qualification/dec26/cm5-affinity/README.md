# CPU eligibility on six Linux workers

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Earlier capacity observation](../cm5-elixirssi/) ·
[Runtime](../../../../tools/cm5-pool/compute.c)

Four OpenMP threads completed a real tile on three allowed CPUs
[before the change](before.log.gz). The v3dv worker now checks every
thread's Linux affinity in the OpenMP team that will execute the tile.
A barrier collects all masks, then one thread checks all 15 nonempty
subsets. Each subset must have at least its thread count in distinct
eligible logical CPUs. The implicit barrier after the check keeps
callbacks behind admission. The same code runs during readiness and
on every tile. An unreadable mask fails closed.

## Observations

* [Six Linux host cases](after.log.gz) exercised readiness and a
  separate CPU tile. Four eligible CPUs passed. Three, one, and two
  threads confined to the same single CPU failed before modifying
  output. Overlapping masks with a valid assignment passed. Software
  mode still ran on one CPU. The [first fixture](fixture.log.gz)
  incorrectly expected child exit 3 from collect_tile, which normalizes
  nonzero exits to 1. The corrected test checks that contract and all
  eight output words.
* [Two TLS workers](same.log.gz) used different slot certificates on
  the same Linux boot. The [coordinator](same-boot-root.log.gz) admitted
  slot zero and rejected slot one for duplicate boot identity. The
  [second worker](same-boot-1.log.gz) never received a welcome. The
  harness stopped the incomplete group before dispatch. This covers
  the existing boot check separately from affinity.
* [Seven Arm Linux boots](arm1.log.gz) used QEMU 10.2.1 TCG on one
  x86-64 host. Each Ubuntu 26.04 Arm virt machine had four Cortex-A76
  vCPUs and 512 MiB. Six private virtio links joined the workers to
  one coordinator. Every worker first restricted itself to three vCPUs,
  failed readiness and restored the original mask. Each then joined.
  [Worker zero](capacity/0.log.gz) also attempted a wrong slot.
  The [coordinator](capacity/6.log.gz) rejected that identity and
  verified six steps of 32,771 points, 144 tiles, final sum 4,031,247.
  The v3dv backend label here selects hardware admission policy.
  The program argument was a dash and the stencil used CPU_ONLY.
  No Vulkan command was issued in this experiment.

The check demonstrates a feasible assignment at one instant. It neither
pins nor reserves CPUs. Other jobs can compete for them, cgroups can
throttle them, and distinct virtual CPUs or SMT threads can share cores.
Boot IDs are self-reported. These Linux tests confer no seL4 device
authority and provide no physical CM5, VideoCore or DMA evidence.

## Reproduction and regressions

Use GCC 15.2 with libgomp, Vulkan headers and loader, OpenSSL, SPIRV-Tools
2026.1 and MPICH 4.3.2. Select available logical CPUs on the test host.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 24,26,28,30 make test-cm5-affinity
    taskset -c 24,26,28,30 make test-cm5-same-boot
    taskset -c 8,10,12,14 make test-cm5-affinity CM5_NET_CC='gcc -O1 -g -std=c11 -Wall -Wextra -Werror -fopenmp -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    taskset -c 0-15 make qualification-cm5-pool
    taskset -c 24-31 make qualification-cm5-network
    taskset -c 0-2 make qualification-cm5-network

[ASan and UBSan](san2.log.gz) passed all six cases. The
[initial attempt](san.log.gz) set CC globally, instrumenting dependencies
of xtask without linking its sanitizer runtime. Scope flags to CM5_NET_CC.
[MPI](mpi.log.gz) passed nine map checks and its fault scenarios.
All 16 TLS scenarios passed with [eight](wide.log.gz) and
[three](narrow.log.gz) available CPUs. In the missing-worker case a
hardware worker with software Vulkan failed [device selection](wide-gpu.log.gz)
or [CPU eligibility](narrow-gpu.log.gz), respectively.

Use the [Arm cross compiler setup](../../dec25/cm5-arm/README.md#reproduce)
and [Mesa packages](../cm5-arm-vulkan/README.md#reproduction).
Set CM5_ARM_KERNEL to the pinned Ubuntu Arm Image if outside the default
cache. Run from the repository root with the extracted toolchain.

    LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu" make qualification-cm5-capacity qualification-cm5-arm qualification-cm5-arm-vulkan \
      CM5_LAB="$work/results" CM5_ARM_SYSROOT="$work/sysroot" \
      CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-"

[Arm regressions](arm-reg.log.gz) passed [CPU](ordinary/), [CPU loss](loss/),
[lavapipe](vulkan/) and [lavapipe loss](vulkan-loss/). Each directory
contains individual guest logs, executable hashes and a JSON result.

The [first host run](host.log.gz) on NFS failed the receiver replay
test's assertion that the running executable path no longer exists
after unlink. The [local build rerun](host-local.log.gz) passed with
the optional external RemoteOS SDL binary absent. The test was unchanged.

    scratch=$(mktemp -d /tmp/cm5-host.XXXXXXXX)
    mkdir "$scratch/tmp"
    make test-host CARGO_TARGET_DIR="$scratch/cargo" BUILD_TMP_DIR="$scratch/tmp"
