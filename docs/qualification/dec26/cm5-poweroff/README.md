# Distinguishing verified work from Linux poweroff

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance](criteria.txt) · [Harness](../../../../mk/qualification.mk) ·
[Disposable PID 1](../../../../tools/cm5-pool/arm_init.c)

The [earlier capacity timeout](../cm5-supervisor/first/6.log) showed
a watchdog soft lockup after CM5_EXIT 0. That timeout already failed
qualification. A different failure escaped the same harness. With only
the injection added, PID 1 exited immediately after the coordinator
verified six steps. Linux [panicked](before/6.log.gz). With panic=-1
and QEMU -no-reboot, the harness still recorded [success](before/result.json).
This historical pass is invalid.

The harness now requires exactly one successful application exit and a
subsequent Linux poweroff message on every directly booted guest, as
well as successful QEMU process status. It rejects kernel panic, Oops
and soft lockup diagnostics. This assumes the test kernels' timestamped
English serial format and trusted logs. Slot 2 on a seL4 board retains
its separate VMM stop or forced board loss checks. The direct Linux
command line requests [all-CPU soft lockup backtraces](https://docs.kernel.org/admin-guide/kernel-parameters.html)
for future diagnosis where supported. The original lockup's cause is
unknown. No timeout increased.

The [fault case](shutdown-panic/6.log.gz) deliberately terminates only the
emulated coordinator's PID 1. The [inner result](shutdown-panic/result.json)
must fail. The [outer check](shutdown-panic/rejection.json) also requires
six verified steps, an exit marker, the kill-init panic and the specific
[slot 6 rejection](shutdown-panic/run.log). Build failure, timeout or
a stale result cannot satisfy that test.

## Reproduce

Use the [Arm cross toolchain and x86 kernel](../cm5-mixed/#reproduction)
on x86-64 Linux. Host GCC 15.2, QEMU 10.2.1 TCG, four vCPUs and 512 MiB
per guest, six private Unix socket links to the coordinator. Mixed runs
use Arm slots 0, 2 and 4 with x86-64 on the other four guests.

    export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu"
    taskset -c 0-19 make qualification-cm5-shutdown qualification-cm5-arm \
        qualification-cm5-capacity qualification-cm5-mixed \
        CM5_LAB="$(mktemp -d)" CM5_ARM_SYSROOT="$work/sysroot" \
        CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" \
        CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-"
    taskset -c 20-31 make test-host

[Host tests](host-final.log.gz) passed, including 548 xtask passes
and 24 ignored. [Arm ordinary](ordinary/6.log), [capacity](capacity/6.log),
[loss](loss/6.log) and [mixed ISA](mixed/6.log) verified all six steps.
The loss test powered off slot 1 during map 5. The coordinator discarded
2,752 partial bytes and retried one tile.

Three additional capacity runs used the same command with only
qualification-cm5-capacity, separate labs and taskset -c 20-31.
[First](repeat1/6.log), [second](repeat2/6.log) and [third](repeat3/6.log)
all passed. These CPUs were disjoint from the main QEMU run. Other
host activity remained possible. This is a short regression series,
insufficient to qualify stability or infer physical shutdown behavior.

[Mixed loss](mixed-loss/6.log) also passed with one retry. Across the
[main suite](final.log.gz) and repeats, all 56 guests in eight positive
scenarios emitted poweroff records. This count excludes the seven guests
in the intentional panic scenario.
