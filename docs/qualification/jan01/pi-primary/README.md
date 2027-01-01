# Prepare a Pi 5B single-UART disk with the PC keyboard installer

[Criteria](criteria.txt) · [Operator warning](../../../../boards/rpi5/CONTROL.txt) ·
[Inputs](inputs) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

**Private lab only. The Pi debug UART is an unauthenticated control
interface.** Use an isolated, trusted peer. Anyone on that link may
start and stop agents or interact with the bootloader. Keep input silent
through the handoff and reboot on framing loss. See the [protocol and
TCB limits](../primary-uart/). No physical operation is authorized.

The original provisioner [rejected](before.gz) the release Pi disk.
The new opt-in profile binds the complete source disk, partition,
Arm virt reader, SD loader, payload and payload length to the
[release build](../../../../boards/rpi5/primary.sha256). The PC disk
retains the compact 1080p diagnostic. The x86-64 UEFI Linux installer
presents the [warning](menu.png) and repeats it at [selection](select-pi5b.png).
It includes no SSH enrollment. Neither the Pi nor PC image carries
the separate management environment. This is a step toward testing
physical control, not a cluster deployment.

## Repeat

Use the [PC compact build](../rebuilt-menu/), [Arm primary build](../primary-uart/)
and [keyboard prerequisites](../paired-media-trace/). Set pc to the PC
source disk and primary to the release build directory. Use absolute
paths on trusted local storage, with MGMT_DEPS and USB_MODULE set.
These synthetic capacities are for QEMU only.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export PC99_BYTES=136315392 PI5B_BYTES=251659776
    export AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
    unset AOS_PI_CONTROL AOS_EFI_PROVISION MGMT_PUB INSTALLER_TRANSFER
    work=$(mktemp -d)
    export PAIR_INPUT="$work/pair"
    mkdir -p "$PAIR_INPUT/diagnostics" "$PAIR_INPUT/arm"
    cp "$pc" "$PAIR_INPUT/diagnostics/agentos-pc99.raw"
    cp "$primary/rpi5b_2gb.raw" "$PAIR_INPUT/diagnostics/agentos-pi5b.raw"
    cp "$primary/virtboot/u-boot.bin" "$PAIR_INPUT/arm/virtboot.bin"
    pins=$PWD/docs/qualification/jan01/pi-primary/inputs
    (cd "$PAIR_INPUT" && sha256sum --strict -c "$pins")
    make GUEST_OS=none qualification-provision-pi-control

Set provision to the printed evidence directory. Rebuilding the PC
GPT and EFI setup can produce new hashes. Use the new successful receipt.

    export BOOT_DISKS="$provision/boot-disks" BOOT_RECEIPT="$provision/result.json"
    jq -e .passed "$BOOT_RECEIPT"
    export PC99_SHA256=$(jq -er .evidence.pc99.sha256 "$BOOT_RECEIPT")
    export PI5B_SHA256=$(jq -er .evidence.pi5b.sha256 "$BOOT_RECEIPT")
    export INSTALLER_OUT="$work/setup" MGMT_RESULT="$work/keyboard"
    make GUEST_OS=none qualification-rehearse-pi-control
    make GUEST_OS=none installer-usb-pi-control-local
    export INSTALLER_SHA256=$(head -c64 "$INSTALLER_OUT/SHA256SUMS")
    make GUEST_OS=none test-installer-local
    make GUEST_OS=none installer-pi-control-kit
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test management

## Evidence

* [Provisioning](provision.json) and [events](events.jsonl) cover
  partition checks and two QEMU EPYC-Milan-v2 desktop boots. The
  [Arm U-Boot reader](reader.gz) rejected the longer Pi payload on
  the virt boot path. It then read all 2,727,076 bytes and computed
  the expected digest without jumping to the Pi code.
* [Keyboard installation](keyboard.json) in QEMU KVM wrote zero bytes
  on both cancellations. After [completion](verified-pi5b.png) and
  shutdown the harness compared both whole disks to their expected pins.
* The [private kit](kit.json) binds CONTROL.txt in [SHA256SUMS](SHA256SUMS).
  The retained copy [verified](copied.txt). Repeating the rehearsal
  with BOOT_DISKS set to that copy and BOOT_RECEIPT set to its
  provision.json [passed](copied.json). The Pi image matched the source
  for its first 96 MiB, with the same [seven FAT files](installed.sha256).
* The [generic local installer](ordinary.gz) refused the control disk
  even with an inherited control flag. The [control menu](old.gz)
  refused the previous diagnostic. A [different virt reader](swap.gz)
  failed profile matching. The [generic transfer](generic.gz) refused
  to drop the required control warning.
* The [default source rebuild](replay.gz) still matched all three
  binary pins. [Host](host.gz) passed 746 focused tests with 212 ignored.
  [Management](management.gz) passed 45 tests with 69 ignored.

The Arm virt control protocol has [separate execution evidence](../primary-placement/).
The Pi payload here was verified as data. No physical Pi, HP, console,
DMA, clock or network behavior follows from these runs.
