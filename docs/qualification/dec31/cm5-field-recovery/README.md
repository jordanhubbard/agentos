# Recovering software Vulkan work from a trusted checkpoint

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions and hashes](versions)

## What crossed the boundary

Each trial ran three separate seven-guest Linux deployments. Slots
0, 2 and 4 ran AArch64 under TCG. Slots 1, 3, 5 and coordinator 6 ran
x86-64 under KVM. The six TLS workers used Mesa software Vulkan. Each
map has 24 tiles of 8,192 pixels. Each output must match a local
integer reference across all 196,608 pixels with 44,979 capped.

1. The original coordinator saved the CPU map and three verified
   compute tiles. It received SIGKILL after the third save before
   credit. PID 1 reaped it and unmounted the private ext4 disk.
2. On a disposable copy, the harness located the first data block of
   the lowest saved compute offset. It replaced the first payload
   byte after the 32-byte checksum with 255. Valid counts end at 128.
   An independent change to the extracted reference file let the host
   verify the exact damaged contents after refusal. The original image
   stayed offline. The replacement deployment had to reject the digest.
3. A new deployment used a fresh copy of the intact image checked
   against its original disk hash. The pinned job had to restore every
   saved result and compute exactly the missing offsets. The final
   49 files had to include all 28 original records unchanged.

The [reader](../../../../tools/cm5-pool/test_field_recovery.rs)
checks boot uniqueness, volume identity, repeated admission refusals,
job ID, individual restore offsets, shader probes, worker dispatches
and per-slot credits. Each phase also uses the KVM startup check.
The [output guard](../../../../tools/cm5-pool/mandelbrot.c) poisons
the CPU result before entering the second map. On exit during restore
it reports success only after checking every caller word. This guards
against partial publication even though both maps produce identical
pixels.

## Results

| Trial | Damaged tile offset | Valid compute offsets staged first | Fresh credits by slot | Verdict |
|---|---:|---|---|---|
| [Pilot](pilot/) | 8192 | 40960, 24576 | 1,6,1,6,1,6 | Failed original reader |
| [First](first/) | 8192 | 40960, 24576 | 1,6,1,6,1,6 | Passed |
| [Repeat](repeat/) | 8192 | 40960, 24576 | 1,6,1,6,1,6 | Passed |

[Original pilot](pilot.gz) exited 2. Its reader assumed one shader probe
in slot zero. That worker probes before the binary and slot refusals
and again before successful admission. The final reader requires all
three probes in order and one on each other slot. Both fresh trials
passed live. The pilot passed offline with the corrected reader.

In each damaged deployment both valid compute tiles reached private
staging. The third failed its digest. All six workers lost their stream
at map zero with no compute tile dispatch. All 196,608 caller words
remained untouched. Recovery restored 24 CPU and three compute tiles,
then executed the complementary 21 compute tiles. The [control](control/)
executed all 24 compute tiles. No private key or disk image is published.
The [CPU cold regression](cpu/) passed with 99 restored and 45 fresh tiles.

[Replay](replay.gz) rejected eight mutations covering a missing
output check, missing restore, different refusal, extra dispatch,
missing shader probe, unchanged damage inventory, omitted dispatch
and a nonzero error count. [Earlier recovery replays](regress.gz)
and [host suite](host.gz) passed, including 682 passed and 167 ignored
in the focused xtask library.

The copies are local and trusted. This tests accidental corruption,
clean unmount after coordinator process loss and restart with the
same binaries and certificates. It offers no protection against a
malicious host, remote split brain or physical GPU faults. No Vulkan
driver state migrates. Each replacement starts a fresh device context.

## Reproduce

Use the [mixed setup](../../dec26/cm5-mixed/) and [disk prerequisites](../cm5-cold/)
with the staged tools on PATH, KVM and Mesa for both architectures.
The two placements ran concurrently on madmax. No timing claim follows.

    d=$(mktemp -d)
    n=first;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-field-recovery CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=repeat;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-field-recovery CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=control;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-vulkan CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    n=cpu;work=$(realpath ../../cm5lab/arm);export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31";export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH";timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-cold CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$d/$n" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic" CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-" CM5_X86_ACCEL=kvm
    make GUEST_OS=none test-cm5-mixed-field-recovery-replay
    taskset -c 20-21 make GUEST_OS=none test-cm5-mixed-crash-replay test-cm5-mixed-cold-replay test-cm5-mixed-resume-replay
    timeout -k 5 1800 taskset -c 24-27 make -j4 test-host BUILD_TMP_DIR="$d/host"
