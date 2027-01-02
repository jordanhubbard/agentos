# From a private setup image through USB readback to both target checks

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Parent](base) · [Setup builds](../ssh-menu-verify/)

The [earlier cold check](../../jan01/ssh-cold/) tested a debug login
on a control copy. The [menu](../ssh-menu-verify/) installed from the
original image. Here the existing writer transfers the private manager
to a disposable USB disk, a second Linux boot inspects it read-only
without the source in its initrd, and a third rejects a damaged duplicate.
The harness stages the **verified good copy** with the original enrollment
for two more sessions. The first monitors installation and verifies the
two output disks, the second checks debug access with zero writable disks.
The fit check still requires the independently pinned enrollment base.

## Repeat on Linux

Use KVM, OVMF, QEMU, cpio, the [writer inputs](../../jan01/media-readback/inputs)
and the [private manager prerequisites](../ssh-menu-verify/). Set USB_KERNEL
to the matching Linux kernel. Use absolute paths for MGMT_DEPS, MGMT_ARM,
USB_MODULE, USB_KERNEL, PI_READER and the private kit. Never pass real
device paths. Keep the source and evidence private. These two fixture
profiles use synthetic 201327104-byte setup media. They do not qualify
arbitrary media sizes.

Follow the [option 4 operator environment](../ssh-menu-verify/OPERATOR.md)
through the exports, then use the following command instead of the direct
setup test. On the original host the matching kernel is beside USB_MODULE.

```sh
set -eu
umask 077
export USB_KERNEL="$(dirname "$USB_MODULE")/linux"
taskset -c 0-7 make GUEST_OS=none test-ssh-usb-install
```

For a fresh menu build use the trusted original result.json, the matching
current directory and PI_READER from the reviewed board pair. Example for
[option 5](../../jan01/control-menu/) with the matching control reader.
Verify all pins independently when crossing machines. Keep the UART
isolated because access grants control without login.

```sh
set -eu
umask 077
export MGMT_PROFILE=compact TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
unset INSTALLER_PRIVATE_EXPORT MGMT_PUB AOS_EXPORT_TAP
export INSTALLER_OUT="$SSH_MENU_OUT/current" SSH_SETUP_RAW="$SSH_MENU_OUT/ssh-setup.raw"
export BOOT_RECEIPT="$INSTALLER_OUT/provision.json"
export PI_READER="$(dirname "$PI_REBUILT")/virtboot/u-boot.bin"
pin="$SSH_MENU_OUT/result.json"
jq -e '.passed and .pi_uart_control and .setup_bytes == 201327104' "$pin"
export INSTALLER_SHA256=$(jq -er .base_sha256 "$pin") INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$pin")
export SSH_SETUP_SHA256=$(jq -er .sha256 "$pin") PC99_SHA256=$(jq -er .pc99_sha256 "$pin") PI5B_SHA256=$(jq -er .pi5b_sha256 "$pin")
export PC99_BYTES=$(jq -er .evidence.pc99.bytes "$BOOT_RECEIPT")
export PI5B_BYTES=$(jq -er .evidence.pi5b.bytes "$BOOT_RECEIPT")
taskset -c 8-15 make GUEST_OS=none test-control-usb-install
```

Use the printed private evidence directory. Require a successful Make
exit, all five rows in results.jsonl, write/result.json, write/targets.json
and debug/result.json. No partial rows authorize an installation. Normal
exit removes setup disk copies and the writer initrd. A killed test may
leave credentials behind. Root on this manager can bypass writer checks.
No SSH service runs on the target disks. The PC display path uses QEMU
screen capture. Arm virt provides the separate live UART. Arm U-Boot reads
the Pi payload without executing it. No real USB, firmware, DMA isolation,
field recovery or physical cluster acceptance follows.

## Failure evidence

A [changed receipt](changed.json) kept the original PC image and FAT
hashes but substituted a different disk ID. Before the change the standalone
menu target [reported success](before.json) despite the [actual ID](before-targets.json).
The original outer build already checked this. To reproduce, follow the
option 4 instructions but set BOOT_RECEIPT to the absolute changed.json
path and use test-installer-ssh-menu-targets. The live test used the
original management binary for the initial write and boot. Its subsequent
monitor-only archive check ran during the source edit. With the fix,
[the same request failed](after.json) before targets.json publication.
The same bounded input snapshot selects the pair and supplies its IDs.
The harness compares requested disk hashes and sizes before manager launch.

* [Crossed profile](cross.gz) ran the control command with option 4
  inputs and stopped at profile selection. [Wrong capacities](control2/write/result.json)
  supplied the diagnostic sizes, each 512 bytes too large for the control
  build. It stopped before a monitored write. Both returned Make exit 2.
* The 1536 MiB setup writer VM hit early Linux memory panics in
  [diag](diag/diagnostic.log.gz), [control](control/control.log.gz),
  [control3](control3/control.log.gz) and [old](old/control.log.gz).
  [diag2](diag2/results.jsonl) did finish at that size. Partial and
  failed attempts are retained. No automatic retry was added.
* [Boot probes](probe/) substituted 201327104 zero bytes for root/raw
  while retaining the original digest. A writer hash rejection indicates
  that init ran. Without a target, one of four quiet boots and two of
  four with initramfs_async=0 panicked at 1536 MiB. With a read-only
  1 MiB USB file, the 1536, 2048 and 3072 MiB probes reached the expected
  mismatch in 3/3, 12/12 and 3/3 boots. These samples do not isolate a
  kernel cause. The setup writer now uses 2048 MiB for the larger initrd.
  Generic writer and all independent readbacks remain at 1536 MiB.
  The confirmation loop stops waiting on a kernel panic.

## Final measurements

Both [diagnostic](final-diag/results.jsonl) and [control](final-control/results.jsonl)
passed all five rows. The monitored stages took 42.938 s and 43.318 s.
Both target receipts match the [original menu runs](../ssh-menu-verify/)
byte for byte. Both operator receipts confirmed stale-session rejection
and revocation. The [diagnostic](final-diag/debug/result.json) and
[control](final-control/debug/result.json) debug boots matched the pins
and had zero writable disks. The cleanup lists record absence of the
staged raw input, copied disks and initrd on normal exit.

The [legacy control check](final-old/results.jsonl) passed all four rows.
The [generic writer](final-writer/results.jsonl) passed all 18 cases.
The [management suite](management.gz) passed 79 with 102 ignored.
[Host checks](host.gz) passed including 761 focused xtask tests with
218 ignored. See [versions](versions). Use the matching small BOOT_DISKS
from the writer inputs for test-media-writer.

    make GUEST_OS=none test-control-usb-readback
    make GUEST_OS=none test-media-writer
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

For the SETUP_BYTES override and a verified diagnostic setup larger than
4 GiB see the [large setup rehearsal](../ssh-usb-size/).
