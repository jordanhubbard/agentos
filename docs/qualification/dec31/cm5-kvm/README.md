# KVM on the four x86 Linux lab guests

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions)

The two [earlier TCG failures](../cm5-boot/) include a Linux RCU stall
before init and a worker unable to connect. Test a separate accelerator
on the available Intel host. Keep both TCG choices available, keep
the original deadlines and run the same workload after launch.
Changing the accelerator also changes the CPU model, interrupt and
clock behavior. This comparison cannot identify a cause of either
previous failure. The sample is too small to establish a failure rate.

The QEMU command selects only KVM with host CPU features and VMX and
SVM off. The [checker](../../../../tools/cm5-pool/test_startup.c)
requires a KVM detection line and a KVM boot line, in order between
the early console and kernel command line. Direct x86 TCG instead
requires Linux's “bare hardware” marker. That string is emitted in
emulation. Neither console is hardware attestation. Preserve both
[serial files](../cm5-console/) for each x86 guest. The three Arm
workers stay on TCG. Network links are private QEMU streams between
guest pairs. Use a trusted host and trusted test images.

## Results

| Affinity | CPU stencil | CPU cut | Mesa Vulkan | Vulkan cut |
|---|---|---|---|---|
| 0–15 | [pass](cpu1/mixed/) | [pass](cpu1/mixed-loss/) | [pass](vk2/mixed-vulkan/) | [pass](vk2/mixed-vulkan-loss/) |
| 16–31 | [pass](cpu2/mixed/) | [pass](cpu2/mixed-loss/) | [pass](vk1/mixed-vulkan/) | [pass](vk1/mixed-vulkan-loss/) |

The first round paired cpu1 with vk1. The second swapped the host
CPU sets. All 56 boot rows passed including 32 KVM detections.
The 48 workers recorded 48 initial dials, zero timeouts and a maximum
reported elapsed value of 37 ms. This covers the port 5307 exchange
through successful connect. It excludes TLS admission and job time.
All four stencil runs verified six steps and the final sum 4031247.
The Vulkan runs verified 196608 pixels in both stages. Both Vulkan
loss runs matched 25 dispatches to 24 credited tiles. This is software
rendering. No physical VideoCore, seL4 device isolation, migration,
cross-host scheduling or native GPU acceptance follows.

The [kernel-only probe](probe.gz) deliberately omitted the initrd,
reached a root mount panic and exited QEMU with status zero. It supplied
the expected Linux marker order only. A separate [invalid KVM device](device.log)
probe exited 1 during KVM initialization. Both probes are excluded
from the deployment counts.

## Reproduction

Use the [pinned Linux lab](../cm5-early/#reproduce) and [tool setup](../cm5-console/#replay-and-reproduce)
including Mesa lavapipe and the cross toolchain. Use a fresh private
directory per invocation. The commands use Bash with work set to the
prepared Arm lab. Combined Make output and return codes are stored in
NAME.gz and NAME.rc. No keys or memory snapshots are included.

    export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
    args=(CM5_ARM_SYSROOT="$work/sysroot" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
          CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    cores=0-15
    timeout -k 10 3400 taskset -c "$cores" make GUEST_OS=none qualification-cm5-mixed CM5_X86_ACCEL=kvm CM5_LAB="$(mktemp -d)" "${args[@]}"
    timeout -k 10 3400 taskset -c "$cores" make GUEST_OS=none qualification-cm5-mixed-vulkan CM5_X86_ACCEL=kvm CM5_LAB="$(mktemp -d)" "${args[@]}"

For the upper set use cores=16-31 and export
`CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"`.
For the port 5307 failure use the lower set and run

    temp=$(mktemp -d)
    gzip -dc docs/qualification/dec31/cm5-connect/persistent.patch.gz | patch -o "$temp/drop.c" tools/cm5-pool/arm_init.c
    timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed CM5_X86_ACCEL=kvm CM5_FIXTURE_INIT="$temp/drop.c" CM5_LAB="$(mktemp -d)" "${args[@]}"

The [drop run](drop/mixed/) returned Make status 2 as expected.
The socket filter applied only to slot 5's rendezvous sockets.
The worker saw 27 completed timeouts and a pending 28th attempt
when the 90-second alarm fired. The coordinator accepted slots 0–4,
released none and launched no map. Worker 5 and the coordinator
recorded signal 14 from their link children and exited with status 99.
The checker reports invalid shutdown receipts for both. The paired
success marker is deliberately absent on failure.

Both [stock TCG](stock/mixed/) and [single-thread TCG](single/mixed/)
passed one CPU deployment on the upper set. Reproduce as follows.

    export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
    for mode in stock single; do
        timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed CM5_X86_TCG="$mode" CM5_LAB="$(mktemp -d)" "${args[@]}"
    done

To repeat the two separate accelerator probes without a root filesystem

    timeout 3 qemu-system-x86_64 -machine q35 -smp 4 -cpu host,vmx=off,svm=off -accel kvm,device=/dev/null -nodefaults -display none -no-reboot
    timeout -k 2 20 qemu-system-x86_64 -machine q35 -cpu host,vmx=off,svm=off -accel kvm -smp 4 -m 512M -nodefaults -display none -serial stdio -serial null -no-reboot -kernel "$work/x86/boot/vmlinuz-7.0.0-14-generic" -append 'console=ttyS0 rdinit=/init panic=-1 earlycon=uart8250,io,0x3f8,115200n8 loglevel=7 softlockup_all_cpu_backtrace=1 cm5_epoch=1 cm5_slot=3'

[Focused replay](focus.gz), [sanitized checks](san.gz) and [host
suite](host.gz) passed. The focused Rust suite reported 676 passed
and 162 ignored. The final host replay includes the two TCG controls
and drop run added after the first focused replay. It rejects profile
swaps and missing, duplicate, substituted or reordered markers.
The final checker also rejects requesting periodic KVM on replay.
All live KVM deployments used stock ticks.

    make GUEST_OS=none test-cm5-kvm test-cm5-console test-cm5-startup test-cm5-connect test-cm5-ticks test-cm5-links
    make GUEST_OS=none test-cm5-kvm test-cm5-console CC="gcc -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
