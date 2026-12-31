# Mixed Linux pool with an admitted worker that stops sending

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Source base](base) · [Versions](versions)

Three Arm TCG workers and three x86 KVM workers connect to one x86 KVM
coordinator over private QEMU links. After TLS admission, x86 worker 1
changes the first output word and sends half the result. In the silent
build it waits up to 45 seconds for TCP EOF with no queued TLS data.
A readable byte, reset or local timeout fails the test. The coordinator
checks its own monotonic time against the original 30 s request budget
before reporting a timeout. Neither test hook changes that budget.
The two clocks measure different intervals, starting at request creation
and after partial transmission respectively.

| Run | Map, offset | Coordinator elapsed ms | Worker wait ms | Discarded bytes including header |
|---|---|---:|---:|---:|
| [CPU](cpu/mixed-silent/) | 5, 1366 | 30030 | 30017 | 2752 |
| [Mesa Vulkan](vk/mixed-vulkan-silent/) | 2, 8192 | 30029 | 29955 | 16404 |

See 1.log.gz and 6.log.gz in each run. Both coordinators finished 23
tiles before retirement and credited 24 after a single retry, zero
to the silent slot for the affected map. CPU step six also verified
with the remaining five workers and sum 4031247. Vulkan matched 25
dispatches to 24 credits and verified all 196608 pixels. This measures
application silence on one stream. It does not test a returning worker,
late suffix injection, a physical network partition, exactly-once
execution, seL4 isolation or VideoCore hardware.

## Reproduction

Use the [mixed lab prerequisites](../../dec26/cm5-mixed/) and
[KVM configuration](../cm5-kvm/). With the cross compiler, sysroot,
kernel and a fresh lab directory configured, run

    make GUEST_OS=none qualification-cm5-mixed-silent CM5_X86_ACCEL=kvm
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The recorded runs used the individual test-cm5-arm cases below with
separate labs. CPU and Vulkan ran concurrently on disjoint CPU sets.
Set d to a fresh absolute scratch directory before running the commands.

    n=cpu;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-silent CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm

    n=vk;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-vulkan-silent CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm

    n=cut;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-loss CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm

    n=vkcut;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-vulkan-loss CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm

Both original power-off controls passed, [CPU](cut/mixed-loss/) and
[Vulkan](vkcut/mixed-vulkan-loss/). All four deployments passed the
seven boot checks. The [host suite](host.gz) passed including 678
focused Rust tests with 164 ignored. Only test builds enable the
silent branch. No production OS behavior was changed or qualified.
