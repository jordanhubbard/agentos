# Reclaiming a Linux worker after supervisor loss

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance](criteria.txt) · [Original claim test](../cm5-claim/) ·
[ElixirSSI capacity findings](../cm5-elixirssi/)

A supervisor can disappear while a tile is starting. The inherited
socket correctly excludes competitors, but a stuck child can hold it
indefinitely. The [new test](../../../../tools/cm5-pool/test_affinity.c)
on the 39a905cf launcher [failed](before.log.gz). Only closing the
fixture's pipe let the child reach its parent check.

The [launcher](../../../../tools/cm5-pool/launch.c) now uses
[_Fork](https://man7.org/linux/man-pages/man2/fork.2.html) and sets
[PR_SET_PDEATHSIG](https://man7.org/linux/man-pages/man2/PR_SET_PDEATHSIG.2const.html)
before exec. It checks the expected parent after arming, explicitly
clears close-on-exec for the work fd even if already numbered 3, and
closes descriptors above the work and optional claim descriptors.
A setup or exec failure exits 3 without publishing a result. The
post-exec parent check remains. The creating thread must stay alive.
Use trusted ordinary binaries without privilege transitions, stable
environment and standard I/O. Fork may cost additional page tables.

The subreaper observes the execed child's PID while that child waits
for EOF before compute_tile. A competitor must fail admission. Kill the
supervisor and wait up to two seconds on the tile pidfd while keeping
the writer open. Require SIGKILL and successful replacement admission.
[Normal](final.log.gz) and [sanitized](san.log.gz) runs passed this
and seven CPU placement checks. This measures an acceptance bound.
A child stopped before arming or stuck in uninterruptible kernel work
can still delay release. No claim about physical GPU reset, seL4
isolation or exclusive storage ownership follows.

## Reproduction

Linux 7.0.0-48-generic x86-64, glibc 2.43, GCC 15.2, QEMU 10.2.1.
Use the [toolchain setup](../cm5-pinning/#reproduce) and separate
temporary CM5_LAB directories. Replace CPU lists where necessary.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    export LP_NUM_THREADS=1 OMP_DYNAMIC=FALSE
    taskset -c 8,10,12,14 make test-cm5-affinity GUEST_OS=none
    taskset -c 8,10,12,14 make test-cm5-affinity GUEST_OS=none CM5_NET_CC='gcc -std=c11 -Wall -Wextra -Werror -O1 -g -fopenmp -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    taskset -c 0-27 make qualification-cm5-pool GUEST_OS=none
    taskset -c 0-23 make test-cm5-same-boot qualification-cm5-network GUEST_OS=none
    taskset -c 18-31 make test-host
    taskset -c 0-19 make qualification-cm5-capacity CM5_ARM_SYSROOT="$work/sysroot" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-"

The [host suite](host.log.gz) passed including 548 xtask tests with
24 ignored. [MPI](mpi.log.gz) passed 17 checks including seven buffer
cases. [TLS](net.log.gz) passed two admission and 32 network cases.
These are Linux process tests using software Vulkan for compute.

The [first Arm run](arm.log.gz) failed at the 120 second QEMU timeout.
[Coordinator serial](first/6.log) shows all six 32,771-point stencil
steps verified and CM5_EXIT 0 followed by watchdog soft lockups.
The [second](retest.log.gz) and [third](third.log.gz) runs passed with
the same source and configuration, including [shutdown](second/6.log)
and [repeat shutdown](third/6.log). Each run used seven four-vCPU
512 MiB Arm Linux QEMU guests and CPU-only work. Host suites overlapped
these runs. The cause remains unknown. Keep shutdown reliability open
and rerun with isolated host CPUs and guest kernel diagnostics before
claiming stability. No native image or physical board changed.
