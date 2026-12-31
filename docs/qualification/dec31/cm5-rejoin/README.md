# Replacing an admitted worker while its old process is alive

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Mixed criteria](criteria.txt) · [Host criteria](negative-criteria.txt) ·
[Source base](base) · [Host and kernel](versions)

Two separate questions matter after a TLS stream times out. Can a
retired process affect a later map by writing on its original stream?
Can an authenticated replacement send a response for an earlier map?

## Reply suffix on the retired stream

The mixed Linux lab runs three Arm TCG workers and three x86 KVM
workers with an x86 KVM coordinator. As in the [silence test](../cm5-silent/),
slot 1 flips the first output word and sends half the map 5 tile.
The coordinator discards 2,752 bytes including the header at 23
completed tiles. It finishes with one retry and zero credits for slot 1.

This time [guest PID 1](../../../../tools/cm5-pool/arm_init.c) keeps the
original process stopped after TCP EOF. A modified worker executable
using the same credentials fails admission. A fresh process running
the pinned binary authenticates during the existing 1.5 s map boundary
window. The fixture stops it after receiving its first assignment,
before execution. Only then does PID 1 resume the old process to try
the missing 2,732 bytes on its retired TLS stream. PID 1 waits for
the old process to exit before resuming the replacement.

| Deployment | Coordinator timeout ms | Slot 1 EOF wait ms | Old and new PID | Map 6 credits by slot |
|---|---:|---:|---|---|
| [First](first/mixed-rejoin/) | 30030 | 30012 | 90 and 196 | 2,6,1,7,1,7 |
| [Repeat](repeat/mixed-rejoin/) | 30030 | 30019 | 90 and 204 | 2,6,2,6,2,6 |

Both old processes reported SSL_write returning 2732. This only records
local acceptance. See 1.log.gz for worker order and 6.log.gz for the
coordinator. Map 6 verified all 32,771 points with no retries, final sum
4031247. The replacement earned six credits in each deployment.
No shared storage, physical host fencing, hardware key protection,
native DMA isolation or exactly-once execution claim follows. The
modified binary fixture reports its own digest honestly. A compromised
worker can lie about that digest. The two processes share a guest and
credential. This tests separation of protocol state across connections.

## Old map number on the new stream

The separate host test uses the network verification workload over real
TLS with software Vulkan. The first worker dies after partial map 5
output. The authenticated replacement computes a map 6 tile, then
labels the response as map 5. This injects a stale header, without
replaying encrypted packets. The [coordinator](stale-root.gz) rejected
the mismatch at offset 8193, attempt 0 and exited 2. Its exit hook
checked every one of the 196,613 prefilled output words. Only five
maps reached verification. See [original](stale-1.gz) and
[replacement](stale-replacement.gz) worker logs.

## Regression coverage and reproduction

The first build included the mixed rejoin changes. It ran alongside
the [Vulkan silence control](vksilent/mixed-vulkan-silent/), followed by
[CPU silence](silent/mixed-silent/) and [power off](loss/mixed-loss/).
The repeat and final controls include the added stale-rejoin injection
in the test worker. Final [CPU silence](silentfinal/mixed-silent/),
[Vulkan silence](vkfinal/mixed-vulkan-silent/) and [power off](lossfinal/mixed-loss/)
all passed. Each top-level log has the run label, .gz and
a corresponding .rc file. The build uses the original timeout budgets.
The [ten host request scenarios](requests.gz) and [expiry suite](expiry.gz)
passed. The existing [publication expiry check](publication.gz) still
observed an untouched output. The [host suite](host.gz) passed with
679 focused tests, 165 ignored. Execution under test is a Linux guest
fixture and host software. There is no production seL4 change.

Use the [mixed setup](../../dec26/cm5-mixed/) and [KVM profile](../cm5-kvm/).
Provide the lab variables and use fresh absolute CM5_LAB directories
for concurrent targets. For the recorded setup, with the staged tools
on PATH and library paths and d an absolute scratch directory, run
each line in a separate subshell. Pairs of deployments used separate
CPU sets. The power-off control used 16–31 initially and 0–15 finally.

    n=repeat;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed-rejoin CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=vkfinal;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-vulkan-silent CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=silentfinal;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-silent CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=lossfinal;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-loss CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=requests;timeout -k 10 260 taskset -c 16-31 make GUEST_OS=none test-cm5-requests CM5_LAB="$d/$n"
    n=expiry;timeout -k 10 500 taskset -c 16-31 make GUEST_OS=none test-cm5-expiry CM5_LAB="$d/$n"
    timeout 1800 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
