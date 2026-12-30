# Fixed-size Linux compute pages

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Regression](../../../../tools/cm5-pool/test_page_size.c)

On d38f7d6af with the regression added, the exec'd probe shortened its
work file to zero and exited successfully. The supervisor subsequently
read the completion word through the invalidated mapping. The
[direct run](direct.log) exited [135](direct.rc) (SIGBUS), and
[Make](before.gz) exited 2. Run the reproducer only in a disposable
checkout with core dumps disabled. Apply the test file and Make rule
from 768147aae to the parent, leaving launch.c, compute.c and worker.h
unchanged. Run the first target below, then run "$CM5_LAB/test-page-size"
directly to observe the signal status.

[Launch](../../../../tools/cm5-pool/launch.c) now fixes the size and locks
the seal set before mapping or forking. [Compute](../../../../tools/cm5-pool/compute.c)
requires all three seals before accepting the length or mapping a page.
Locking the set prevents a worker from adding a future-write restriction.
The regression exercises both a probe and a CPU tile across exec. It
requires EPERM for shrink, growth and adding a seal, then checks every
output word. Separate consumer processes accept the full set and reject
no seals and each single missing seal with status 3.

This protects the mapping extent. Mapped bytes including the completion
flag remain writable. A trusted executable and independent result checks
remain necessary. Replace both halves together and refresh pins. No
native tile ABI, kernel, capability or DMA change is involved.

## Reproduce

Use Linux x86-64, GCC 15.2, OpenMP, MPICH, Mesa llvmpipe and SPIRV-Tools
as in the [pool setup](../../../../tools/cm5-pool/README.md). Use separate
empty lab directories for concurrent runs. The host used QEMU 10.2.1,
Rust 1.98.0 and the Microkit 2.3.1 agentOS e60776ac four-board SDK.
Each compressed build log has an adjacent exit status file.

    export CM5_LAB=$(mktemp -d) LP_NUM_THREADS=1 OMP_DYNAMIC=FALSE
    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    make GUEST_OS=none test-cm5-page-size test-cm5-probe-binding test-cm5-affinity
    ASAN_OPTIONS=detect_leaks=0 make GUEST_OS=none test-cm5-page-size test-cm5-probe-binding test-cm5-affinity CM5_NET_CC="gcc -std=c11 -Wall -Wextra -Werror -fopenmp -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
    make GUEST_OS=none test-cm5-probe-mpi qualification-cm5-pool
    make GUEST_OS=none test-cm5-requests test-cm5-jobs
    make GUEST_OS=none qualification-cm5-network test-cm5-timeouts test-cm5-same-boot
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

[Focused](page.gz), [sanitized](san.gz), [MPI](mpi.gz),
[requests and jobs](tls.gz) and [network](network.gz) passed.
The [final pool run](pool-final.gz) also exercised the new mandatory
resize test. Both [initial](host.gz) and [final](host-final.gz) host
runs passed with 662 focused xtask tests and 144 ignored.

## QEMU

Use the [Arm environment](../../dec29/cm5-completion/README.md)
and [mixed toolchain](../../dec26/cm5-mixed/README.md). Set ARM to the
directory containing cross, sysroot and x86. The [initial attempt](fleet.gz)
exited 2. The external kernel passed its hash check but the worker
profile also resolves the in-tree kernel path. Stage the same pinned
image there in a clean build directory and use the normal guest default.

    sha256sum "$CM5_ARM_KERNEL" "$ARM/x86/boot/vmlinuz-7.0.0-14-generic"
    mkdir -p _build/guest-images
    cp -n "$CM5_ARM_KERNEL" _build/guest-images/ubuntu-26.04-aarch64-Image
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 10 3400 taskset -c 0-23 make -j6 qualification-cm5-six-vmm CM5_LAB="$(mktemp -d)"
    make GUEST_OS=none qualification-cm5-six-replay CM5_SIX_PROOF="$PWD/docs/qualification/dec30/cm5-page-size" CM5_LAB="$(mktemp -d)"
    timeout -k 10 3400 taskset -c 0-23 make GUEST_OS=none qualification-cm5-mixed qualification-cm5-mixed-vulkan CM5_X86_KERNEL="$ARM/x86/boot/vmlinuz-7.0.0-14-generic" CM5_LAB="$(mktemp -d)"

Expected Arm and x86 kernel SHA256 respectively

    94e37ccd7694d894e0d21f3f7c2e964046c77ce1c9208e11aa62fc98eb621696
    6f11cd68fc0d181bb4f9a72e2d0ec6a1c2a69a59f7b9bd6bf9538630d1102456

[Four deployments](six.gz) each booted a coordinator and six Arm
seL4 systems with Linux worker guests. The [archive replay](replay.gz)
passed four checks including changed receipt, credit and schedule tests.

| Coordinator | Verified result | Intervention |
|---|---|---|
| [Stencil](six/6.log.gz) | Six steps, 32771 points, final sum 4031247 | None |
| [Stencil loss](six-cut/6.log.gz) | Same | Slot 2 killed, 2752 bytes discarded, step 5 retried one tile |
| [Vulkan](six-vulkan/6.log.gz) | 196608 pixels, 44979 capped, zero errors | None |
| [Vulkan loss](six-vulkan-cut/6.log.gz) | Same | Slot 2 killed, 16404 bytes discarded, one tile retried |

Recovery recomputes pure tiles. These runs establish neither exactly-once
execution nor VM migration. All shaders used software Vulkan. Physical
CM5, VideoCore, local device authority and DMA containment remain open.

The [mixed series](mixed.gz) passed all four additional seven-VM
deployments with three x86-64 and three Arm workers and an x86-64
coordinator, all running Linux directly under QEMU. [CPU](mixed/6.log.gz)
and [CPU loss](mixed-loss/6.log.gz) reached the same final sum.
[Software Vulkan](mixed-vulkan/6.log.gz) and [Vulkan loss](mixed-vulkan-loss/6.log.gz)
matched the same pixel counts. In the latter run 24 of 25 dispatches
received credit. Per-slot executable hashes and serial logs are retained.
This exercises a shared job protocol across ISAs. Each ISA runs its own
executable.

## OS regression

The [gate](gate.gz) [exited zero](gate.rc) in a clean clone of
768147aae8fbf3ce5c65a0cefde301c8e487bb7a with the pinned submodules
and guest inputs from the [paired setup](../../dec29/paired-software/).

    timeout -k 10 3600 taskset -c 24-31 make gate QEMU_TEST_TIMEOUT=300

47 QEMU PASS records cover 27 Arm, ten x86-64 and ten RISC-V cases,
including the two-guest VNET routing and durable reconciliation check
on Arm. The hosted runtime and page regression sources matched the
clone byte for byte. The subsequent pool change added the resize
regression as a prerequisite to qualification-cm5-pool. The final
pool and host runs above cover that Make change. The gate overlapped
separate QEMU experiments on disjoint CPU affinities. It establishes
no physical or trace cost qualification.
