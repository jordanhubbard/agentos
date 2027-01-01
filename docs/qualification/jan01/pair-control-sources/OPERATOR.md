# Build both QEMU admission targets from one offline archive

Use an x86-64 Linux build workstation. Keep the entire archive and build
private. Only deploy these images to disposable QEMU VMs. The PC kernel
expects its particular management path and the Arm control UART occupies
an emulator address. Neither output is suitable for the physical HP or Pi.
The two Linux managers hold administrator access during the test.

## Build without a source checkout

Use the [PC toolchain](../usb-pcbuild/versions) and [Arm tools](../arm-control-rebuild/versions)
including GNU Make and tar, Rust, zstd, GRUB EFI tools, GPT fdisk, mtools,
Clang, LLD, AArch64 GNU cross tools, Bison, M4, Flex, dtc and FAT tools.
Use the pinned Linux versions for reproducibility. Allow several GiB
for build outputs. Use trusted private storage and short paths without
spaces. For separately unpacked tools set BISON_PKGDATADIR, M4 and
LD_LIBRARY_PATH along with PATH. Do not provide any signing keys.

Verify the [archive digest](kit.sha256) independently before extraction.
Use absolute paths for KIT (directory with pair-sources.tar) and PIN
(trusted kit.sha256). Do not trust a digest from an unverified archive.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    (cd "$KIT" && sha256sum --strict -c "$PIN")
    work=$(mktemp -d)
    tar xf "$KIT/pair-sources.tar" -C "$work"
    timeout -k 10 1600 make -C "$work" -j2
    cat "$work/result.json"

Require a zero build exit, both sets of checks and a fresh success record.
Discard failed outputs. Use a fresh extraction for each build.

## Exercise the installed pair in the reporting checkout

The archive supplies the target builds. Running the installer and cluster
also needs the matching agentOS checkout, cached Cargo test dependencies,
KVM, QEMU, OVMF, the [manager and USB module](../pair-keyboard/),
loopback SSH and local temporary storage with hard links and O_TMPFILE.
The harness controls fresh virtual disks. It takes no physical disk argument.

    export MGMT_PROFILE=compact MGMT_DEPS USB_MODULE
    unset BOOT_DISKS BOOT_RECEIPT INSTALLER_OUT INSTALLER_SHA256 INSTALLER_HOST_SHA256
    unset PAIR_INPUT MGMT_PUB INSTALLER_PRIVATE_EXPORT QEMU_PAIR_MEDIA AOS_PC99_DISPLAY
    unset PC99_BYTES PI5B_BYTES PC99_SHA256 PI5B_SHA256 AOS_TEST_ADDRESS PAIR_DEBUG_SECONDS
    export MGMT_ARM="$work/arm/admission"
    export PC99_ADMIT_DISK="$work/pc/build/agentos-pc99.raw"
    export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_LATE_FLAGS=1
    export AOS_PORT_AUDIT=1 AOS_QUEUE_AUDIT=1
    export PAIR_STATE="$(mktemp -d)/state"
    make GUEST_OS=none install-qemu-pair-local
    unset PC99_ADMIT_DISK MGMT_ARM USB_MODULE
    make GUEST_OS=none check-qemu-pair
    make GUEST_OS=none boot-qemu-pair
    make GUEST_OS=none check-qemu-pair
    MGMT_JOURNAL="$PAIR_STATE/journal" make -s GUEST_OS=none management-journal-list

Keep PAIR_STATE private. Each boot is bounded and exits. See the
[operator window](../pair-access/) for live SSH and the [recovery
guide](../usb-recover/) for incomplete installations and boots.
