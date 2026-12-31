# Mixed Linux coordinator recovery after a saved tile

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions and binary hashes](versions)

Three AArch64 TCG and three x86-64 KVM workers served one x86-64 KVM
coordinator on six isolated QEMU links. Each deployment used fresh
credentials and a different job. The CPU stencil covered 32,771 points
in six steps of 24 tiles. The [original worker replacement](../cm5-rejoin/)
kept the same coordinator. Here all seven original pool processes exit.

The [test-only cut](../../../../tools/cm5-pool/network.c) sends SIGKILL
after saving the third verified tile of map five, before credit. The
coordinator's [PID 1](../../../../tools/cm5-pool/arm_init.c) checks the
signal and reaps the process. It changes one hex digit of the selector
saved separately at enrollment. The wrong job fails the selector check
before listen. The correct job starts on port 5308 with the original
roster. Each worker supervisor requires exit 2 before starting its new
worker. There is no barrier requiring simultaneous retirement. The
two-second worker delay is a fixture assumption. A slow restart can
fail the test. TLS authenticates all six slots again.

| Deployment | Restored by step | New credits on step five by slot | Final sum |
|---|---|---|---:|
| [Pilot](pilot/mixed-resume/) | 24,24,24,24,3,0 | 2,4,2,7,2,4 | 4031247 |
| [First](first/mixed-resume/) | 24,24,24,24,3,0 | 2,5,2,5,2,5 | 4031247 |
| [Repeat](repeat/mixed-resume/) | 24,24,24,24,3,0 | 2,4,2,6,2,5 | 4031247 |
| [Uninterrupted](control/mixed/) | no checkpoint | all 24 fresh | 4031247 |

The [reader](../../../../tools/cm5-pool/test_mixed_resume.rs) checks
the coordinator's ordered transcript from link readiness to exit,
including two admissions, selector equality, exact restore and credit
counts, and every verified step sum. It checks worker disconnect and
exit markers separately. The pilot preceded the reader and was checked
offline. First and repeat ran it live. [Replay](replay.gz) also refused
seven mutations of the repeat, covering changed selector, restore count,
missing refusal, false credits, wrong sum, missing kill and missing
worker disconnect. [Host suite](host.gz) passed including 682 passed
and 167 ignored in the focused xtask library.

These 99 restored tiles and 45 fresh credits describe accepted results.
Workers can have performed additional uncredited computation. The
selector and checkpoint live in the same trusted guest RAM. This
experiment cannot establish reboot survival, remote failover, fencing,
exactly-once execution, production restart automation, seL4 isolation,
physical CM5 behavior or VideoCore execution.

## Reproduce

Follow the [mixed lab setup](../../dec26/cm5-mixed/) with the staged
tools on PATH and the Arm lab at ../../cm5lab/arm. Use private scratch
and available KVM. Run sequentially with fresh directories.

    d=$(mktemp -d)
    n=first;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed-resume CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=repeat;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed-resume CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=control;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    make GUEST_OS=none test-cm5-mixed-resume-replay
    taskset -c 24-27 make -j4 test-host BUILD_TMP_DIR="$d/host"
