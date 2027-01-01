# Keyboard installation through primary-UART SSH admission

[Criteria](criteria.txt) · [USB installer](../../../../tools/management/installer.c) · [Harness](../../../../xtask/tests/management/primary.rs) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

Use only for QEMU. This opt-in profile puts the 66 MiB PC99 admission
image and the 96 MiB Arm virt release image in one 128 MiB x86-64 UEFI
setup disk. Choose **Arm virt admission (single UART)** for the
[primary bridge](../primary-ssh/). The setup VM uses its USB keyboard
without enrollment, NIC or serial console. The post-install SSH shell runs
in a separate management VM. No manager keys are embedded in setup.

## Reproduce

Use [keyboard prerequisites](../pair-keyboard/#reproduce), including
USB_MODULE, MGMT_DEPS, KVM, OVMF and PC99_ADMIT_DISK, and a verified
[primary build](../primary-uart/#reproduce) in PRIMARY_OUT. Leave
MGMT_PUB unset. Use fresh absolute private paths. Run from the checkout.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    work=$(mktemp -d)
    export USB_ADMISSION_INPUT="$work/inputs" INSTALLER_OUT="$work/setup"
    mkdir "$USB_ADMISSION_INPUT"
    cp "$PC99_ADMIT_DISK" "$USB_ADMISSION_INPUT/pc99.raw"
    cp "$PRIMARY_OUT/qemu_virt_aarch64.raw" "$USB_ADMISSION_INPUT/arm-virt.raw"
    make GUEST_OS=none installer-usb-primary-local
    export INSTALLER_SHA256=$(head -c64 "$INSTALLER_OUT/SHA256SUMS")
    mkdir -p "$work/only/virtboot"
    cp "$PRIMARY_OUT/virtboot/u-boot.bin" "$work/only/virtboot/"
    export PRIMARY_OUT="$work/only" MGMT_RESULT="$work/result"
    unset USB_ADMISSION_INPUT PC99_ADMIT_DISK MGMT_ARM
    taskset -c 8,10,12,14 make GUEST_OS=none test-primary-install
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test management

Use available CPUs for affinity. For the retained private four-file kit,
use its directory for both PRIMARY_OUT and INSTALLER_OUT. Check all files
against [this independent manifest](SHA256SUMS) and use the installer
digest from that manifest. Run only the test step with a fresh MGMT_RESULT.
Rebuilt setup hashes can vary. The two installed disk pins and external
virt firmware pin are fixed. The harness uses only new disposable regular
files for writes. Do not point it at devices.

## What the checks establish

The run keeps open descriptors to both new files through setup shutdown
and checks their device, inode and digest. The Arm file is renamed to
disk.raw, checked against its held descriptor, attached read-only to
QEMU virt under U-Boot and checked again after QMP shutdown. The PC
file is checked at both boundaries but not booted here. The private
directory, host, QEMU, firmware and manager are trusted. This checks
identity at observation points, not malicious concurrent replacement.
A successful readback cannot establish power-loss durability.

[Initial run](boot.gz) completed in 76.49 seconds with 14 SSH replies
and [both cancellations](initial-keyboard.json) at zero bytes written.
The original menu did not distinguish UART count. The revised
[selection screen](keyboard/select-arm-virt.png) identifies the profile.
The [old profile](stock2.gz) still builds with its previous
[init executable](menu.sha256). Both [old payload in new profile](foreign2.gz)
and [new payload in old profile](reverse2.gz) were rejected before setup
publication. A [wrong setup digest](wrong.gz) failed before test startup.

The [new build](named.gz) retains the FAT block count warning
(130048 found, 129024 requested). GPT verification and embedded
EFI/initrd [checks](check.gz) passed. No inference about physical firmware
or flash persistence follows. [Host](finalhost.gz) passed including
744 focused tests, 211 ignored. [Management](tests.gz) passed 40, 66
ignored. Hardware, PC runtime, installer SSH, guest migration and the
production OS gate are outside this test.

The [repeat](repeat.gz) completed in 75.76 seconds using the revised
setup and only virtboot/u-boot.bin in PRIMARY_OUT. Both
[cancellations](keyboard/result.json) again recorded zero writes.
[Runtime](result.json) received 426 console bytes and 14 matching
[SSH replies](runtime/node.jsonl.gz). The first worker advanced from
3,801 to 13,664, then stayed at 18,777 after stop. Key removal denied
a new login and target shutdown terminated the bridge.
