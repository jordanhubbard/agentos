# Separate mixed Linux consoles for x86

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Versions](versions) · [Parent](base)

The two previous unobserved slot 3 logs
([first](../cm5-boot/plain/mixed/3.log.gz),
[repeat](../cm5-boot/plain-repeat/mixed/3.log.gz)) contain kernel output
inside a link record. They remain failures. Direct mixed Linux slots
1, 3, 5 and 6 now keep ttyS0 and QEMU diagnostics in N.kernel and
send fixture output to ttyS1 in N.log. Arm retains the existing console.
PID 1 checks the slot against /role. After the success line and
tcdrain, it writes the slot and Linux boot UUID via /dev/kmsg.
The checker requires this record before kernel poweroff, matching
fixture UUID, command, epoch and complete startup and exit records.
Line numbers are local to each stream. This trusts the lab, PID 1
and its files. A UUID pairs captures without authenticating them.

| Run | Host CPUs | Observer | Result |
|---|---|---|---|
| [CPU](cpu/mixed/) and [cut](cpu/mixed-loss/) | 0–15 | off | six verified steps each |
| [Vulkan](vulkan/mixed-vulkan/) and [cut](vulkan/mixed-vulkan-loss/) | 16–31 | on | both fields verified, cut credited 24 of 25 dispatches |
| [Forced overlap](noise/mixed/) | 0–15 | on | all three x86 workers emitted the kernel marker between writes and retained complete connection lines |
| [CPU repeat](plain/mixed/) | 16–31 | off | six verified steps |

Each run used seven QEMU Linux guests. The [test patch](overlap.patch)
drains a prefix before writing the kernel marker and then sends the
suffix. Observation uses one thread snapshot per sample with separate
file sizes. The reader requires equal timestamps and thread counters
in both schedules. Empty windows remain unmeasured. The previous
[stall and dial failures](../cm5-boot/) remain unresolved. These runs
exercise Mesa software Vulkan. They establish no native seL4, device,
physical or production OS behavior.

## Replay and reproduce

Use [the same inputs and affinity](../cm5-boot/#reproduce) with fresh
private labs. Set work to the prepared Arm lab. Each outer log has a
matching rc file. The first five captures are replayed by test-host.
The extra plain run is a separate affinity check.

    make GUEST_OS=none test-cm5-console test-cm5-boot-watch test-cm5-boot-span
    make GUEST_OS=none test-cm5-console test-cm5-boot-watch CC="gcc -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
    args=(CM5_ARM_SYSROOT="$work/sysroot" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
          CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed CM5_LAB="$(mktemp -d)" "${args[@]}"
    temp=$(mktemp -d)
    patch -o "$temp/noise.c" tools/cm5-pool/arm_init.c <docs/qualification/dec31/cm5-console/overlap.patch
    timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed CM5_FIXTURE_INIT="$temp/noise.c" CM5_BOOT_WATCH=1 CM5_LAB="$(mktemp -d)" "${args[@]}"
    export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
    timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none qualification-cm5-mixed-vulkan CM5_BOOT_WATCH=1 CM5_LAB="$(mktemp -d)" "${args[@]}"
    timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed CM5_LAB="$(mktemp -d)" "${args[@]}"
