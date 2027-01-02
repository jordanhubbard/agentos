# Rebuilding the Pi 5B disk and its QEMU reader without a binary SDK

[Criteria](criteria.txt) · [Build harness](../../../../xtask/tests/management/pi_disk.rs) · [Disk recipe](../../../../boards/rpi5/source-disk.mk) · [Hardware issue](https://github.com/jordanhubbard/agentos/issues/468)

Use this path for the standard keyboard diagnostic profile. It produces
the 96 MiB input for the host menu and the separate Arm virt U-Boot
reader. The reader stays off the Pi disk. Neither file is a complete
installation or the Pi UART control profile.

## Prepare

Use the [historical toolchain and Cargo cache](../pi-sdk-rebuild/reproduction.md),
[SDK sources](../pi-notices/) and [board build dependencies](../../jan01/usb-rebuild/).
PI_SOURCE_KIT and sdk.tar.gz are unnecessary. Use a trusted x86-64 Linux
host, a clean environment, short absolute paths without spaces and fresh
private storage. Set ARM_INPUTS to a directory containing only the
[five pinned files](inputs.sha256). These can be collected without
building another disk. From the repository root with a new destination

    set -eu
    umask 077
    mkdir -p "$ARM_INPUTS/fw"
    curl -fsSL --max-time 300 https://codeload.github.com/u-boot/u-boot/tar.gz/refs/tags/v2024.07 -o "$ARM_INPUTS/boot.tar.gz"
    firmware=https://raw.githubusercontent.com/raspberrypi/firmware/65b6a5a78b5b8e9e9f1832ade0bb8749bca72c98/boot
    for f in LICENCE.broadcom bcm2712-rpi-5-b.dtb fixup4.dat start4.elf; do
        curl -fsSL --max-time 300 "$firmware/$f" -o "$ARM_INPUTS/fw/$f"
    done
    expected="$PWD/docs/qualification/jan02/pi-source-disk/inputs.sha256"
    (cd "$ARM_INPUTS" && sha256sum --strict -c "$expected")

The recorded runs used local copies. The builder checks the staged
files before unpacking or compiling. The Pi firmware and DTB remain
external inputs. The original [SDK identity failure](../pi-sdk-paths/)
still applies. Cargo uses offline mode. We did not isolate networking.

## Build

    unset PI_SOURCE_KIT MICROKIT_SDK SEL4_SDK
    export ARM_INPUTS PI_CARGO_HOME PI_RUSTUP_HOME PI_SDK_SOURCES
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    lab=$(mktemp -d)
    MGMT_RESULT="$lab/full" make GUEST_OS=none rebuild-pi-source-disk
    cat "$lab/full/result.json"
    export PI_REBUILT="$lab/full/work/pi.raw"

The source path checks the staged repository files against the original
[manifest](../../jan01/usb-rebuild/sources.sha256) except for the kit's
standalone Makefile. It shares SDK compilation and PD linking with the
comparison run. Both CNode reports must equal admission.caps. U-Boot uses
the pinned loader policy. This separate disk recipe keeps the archived
standalone kit unchanged. The [ten output pins](../../../../boards/rpi5/rebuild.sha256)
guard against drift between recipes.

## Findings

The [UTC pilot](first.json) failed FAT identity after all seven files
passed. [Directory timestamps](pilot.txt) showed midnight UTC instead of
17:00 the preceding day. Setting TZ=UTC7 for mformat and mcopy fixes the
historical local time independently of the caller. Pi-only pilots with
[UTC](final.json) and [JST-9](second-root.json) then matched all nine
Pi outputs. The menu also needs the sibling reader, added after those
pilots.

[Appended U-Boot data](changed.json), [missing firmware](missing.json)
and a [linked input](linked.json) each failed before the SDK build.
[Existing output](existing.gz) was refused with the witness intact.
[Host](host.gz) passed including 771 library tests with 221 ignored.
[Management](mgmt.gz) passed 90 with 122 ignored. [SDK image](image.gz),
[mutation checks](detect.gz) and [notice export](notices.gz) passed.

## Dual-board checks and keyboard setup

The [first complete run](full.json) and [repeat under JST-9](repeat-long.json)
matched all ten outputs. Direct cmp of the two pi.raw files and both
virtboot/u-boot.bin files succeeded. See [payload hashes](full.sha256),
[SDK build](full-build.gz), [Pi link](full-payload.gz), [virt link](full-virt.gz)
and [U-Boot and FAT logs](full-disk.gz). The SDK build still reports
RWX LOAD segments. No page protection conclusion follows.

Use the [PC source kit](../../jan01/usb-pcbuild/) and the
[keyboard prerequisites](../../jan01/keyboard-menu/). The PC path
still uses its own prebuilt SDK and public development signing seed.
For the following virtual rehearsal, the [answers](answers) select
option 2, 8,000,000,000 PC bytes and 16,000,000,000 Pi bytes. Use new
private storage. No USB block device is required or selected.

    unset PAIR_INPUT PC99_BYTES PI5B_BYTES MGMT_PUB INSTALLER_PRIVATE_EXPORT MEDIA_INVENTORY
    export PC_REBUILT="$pc/build/agentos-pc99.raw" MGMT_DEPS USB_MODULE
    make GUEST_OS=none test-rebuilt-menu
    /usr/bin/timeout -k 10 900 make GUEST_OS=none install-media < docs/qualification/jan02/pi-source-disk/answers

The [two rejection tests](menu-reject.gz) passed. The local timeout
wrapper lost stdin with both [pipe](menu.gz) and [file](keyboard.gz)
input. GNU timeout accepted the file. The [provisioner](provision.json)
validated the PC diagnostic and read the Pi payload in Arm virt without
executing it. The [installer build](installer.stderr.gz) reports a block
count warning. The [partition check](setup-layout.txt) verified both GPT
and the separate 126 MiB FAT extracted from the 128 MiB setup image.
The [keyboard run](keyboard.json) recorded zero bytes written on both
cancellations, then verified both target hashes. The [transfer](media.json)
contains no SSH enrollment. Each build can assign a fresh PC GPT identity.

[Setup](setup.json) passed. The [receiver](receiver.json) repeated both
writes and cancellations from the selected package. [Target validation](written.json)
confirmed both PC boots, Pi firmware readback and scratch cleanup.
The [retained private copy](verify.gz) independently passed
make GUEST_OS=none verify-installer-transfer with TRANSFER_DIR set to
the copy, TRANSFER_SHA256 set to the manifest digest in setup.json,
PC99_BYTES=8000000000, PI5B_BYTES=16000000000 and TRANSFER_SETUP_BYTES=134217728.
No physical writes, real Pi boot, installed management service, cluster
installation or public redistribution clearance are implied.
