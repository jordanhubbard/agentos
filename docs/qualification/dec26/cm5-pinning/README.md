# Binding four Linux compute threads

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Earlier eligibility check](../cm5-affinity/) ·
[Worker](../../../../tools/cm5-pool/compute.c) ·
[Fixture](../../../../tools/cm5-pool/test_affinity.c)

## Evidence and decision

The earlier admission test found a feasible assignment. With four CPUs
available the [new callback failed on that worker](before.log.gz).
Readiness succeeded but a callback still had a multi-CPU mask.

For the v3dv profile, including CPU-only jobs, search each of four
threads' eligible CPUs in ascending order. If a choice strands another
thread, backtrack. Consider at most four distinct candidates per thread
because at most three are occupied by the other threads in any solution.
Each thread binds itself and reads its mask back. A barrier keeps callbacks
behind successful binding. After the worksharing barrier restore each
original mask before driver startup. A failed operation exits the child
and its result receives no credit.

The [seven cases](final.log.gz) also [passed under ASan and UBSan](san2.log.gz).
Each callback checks a singleton mask and returns its current CPU with
its result. The supervisor checks all eight words and the observed CPU
set. The child checks restoration of the main thread's mask. The final
case forces a chain of reassignments through overlapping masks. Rejected
cases must leave all words untouched. Software mode still permits four
threads sharing one CPU.

This does not reserve CPU time, prevent external affinity changes or
identify physical cores. Sibling threads and vCPUs may share resources.
No CM5, VideoCore, seL4 scheduling or DMA claim follows.

## Reproduce

Use the [host and Arm setup](../cm5-affinity/#reproduction-and-regressions)
with a separate CM5_LAB per invocation. Use available CPUs on your host.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 24,26,28,30 make test-cm5-affinity
    taskset -c 8,10,12,14 make test-cm5-affinity CM5_NET_CC='gcc -O1 -g -std=c11 -Wall -Wextra -Werror -fopenmp -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    taskset -c 24-31 make test-cm5-same-boot qualification-cm5-network
    taskset -c 20-22 make qualification-cm5-network
    LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu" timeout -k 15 420 taskset -c 0-19 make qualification-cm5-capacity CM5_ARM_SYSROOT="$work/sysroot" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-"

The [first Arm run](initial.log.gz) [failed](initial/) because the
harness expected the previous rejection expression. Updated both the
Arm and restricted Linux assertions. The [rerun](arm.log.gz)
[passed on seven Linux Arm QEMU boots](armtest/). All six workers
refused three CPUs, then joined with four. The coordinator verified
six steps of 32,771 points each. No shader was supplied.

The [eight-CPU run](net.log.gz) passed the same-boot test and 32
network cases. It started before the restricted-CPU assertion update.
The [three-CPU rerun](narrow.log.gz) passed all 32 network cases
with the new assertion. The missing worker failed [device selection](net-gpu.log)
with eight CPUs and [assignment](narrow-gpu.log) with three.
[make test-host](host.log.gz) passed with the SDL helper, including
547 xtask tests passing and 21 ignored.
