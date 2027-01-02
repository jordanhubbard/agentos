# Verify option 5 after both remote writes

[Criteria](criteria.txt) · [Starting commit](base) · [Physical acceptance](https://github.com/jordanhubbard/agentos/issues/468)

**The Pi debug UART grants control without login.** Keep the cable
physically isolated. SSH authenticates the dedicated Linux manager.
It does not protect that connector or provide a shell inside either
installed system. Use [option 4](../ssh-target-readback/) if the control
interface is unnecessary.

## Reproduce with disposable QEMU disks

Follow the [control menu](../control-menu/) prerequisites and set
PC_REBUILT, PI_REBUILT, MGMT_DEPS, USB_MODULE and MGMT_ARM. Use the
compact desktop and the [primary Pi release](../primary-uart/) with
its own virtboot/u-boot.bin. Use short paths on private Linux storage
outside the repository. No physical disk is needed.

```sh
set -eu
umask 077
unset PAIR_INPUT MGMT_PUB INSTALLER_PRIVATE_EXPORT
export MGMT_PROFILE=compact TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export PC_REBUILT PI_REBUILT MGMT_DEPS USB_MODULE MGMT_ARM
lab=$(mktemp -d)
export SSH_MENU_OUT="$lab/kit"
make GUEST_OS=none install-media < docs/qualification/jan01/control-menu/plan
```

The plan uses synthetic byte capacities. Protect the successful receipt
independently and set PIN to that trusted file. A fresh build produces
different SSH identities. Never publish the enrolled setup disk, base
image or operator private key.

```sh
jq -e '.passed and .pi_uart_control and (.physical == false)' "$PIN"
export INSTALLER_OUT="$SSH_MENU_OUT/current"
export SSH_SETUP_RAW="$SSH_MENU_OUT/ssh-setup.raw"
export INSTALLER_SHA256=$(jq -er .base_sha256 "$PIN")
export INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$PIN")
export SSH_SETUP_SHA256=$(jq -er .sha256 "$PIN")
export PC99_SHA256=$(jq -er .pc99_sha256 "$PIN")
export PI5B_SHA256=$(jq -er .pi5b_sha256 "$PIN")
export SETUP_BYTES=201327104 PC99_BYTES=136315392 PI5B_BYTES=251659776
export PI_READER="$(dirname "$PI_REBUILT")/virtboot/u-boot.bin"
export MGMT_RESULT="$lab/readback"
make GUEST_OS=none test-installer-ssh-control-targets
```

Replay recorded profile checks and frame packets without keys or disks.

```sh
MGMT_RESULT="$PWD/docs/qualification/jan01/ssh-control-readback/final" \
  make GUEST_OS=none check-installer-ssh-control-targets
```

## Evidence and limits

[Enrollment](installer.json) passed previous and current operator checks,
[rotation](rotation.json), monitored writes and a separate debug session.
The attached Arm virt console is independent of the Pi disk.

[First](live/result.json) and [final](final/result.json) live checks took
39.590 and 37.318 seconds respectively. Each used restricted loopback
SSH, a KVM UEFI installer without COM, two disposable USB disks and
a distinct PC VM. The operator saw the UART warning, cancelled before
writing and verified both disk hashes. After USB release, two display
packets returned through the same manager boot. The test checked the
root PTY, wrong host and operator refusals, and denial of new logins
after removing the live key. The immutable setup retains enrollment.

The harness checked the original open files and disk hashes on both
sides of [two further PC boots and Pi readback](live/targets.json).
Arm virt U-Boot read 2,727,076 bytes of agentos.img with the expected
[primary digest](../../../../boards/rpi5/primary.sha256). The first run's
terminal transcripts and target logs are under live/. Neither run
executed the Pi payload or tested a physical USB, UART or DMA boundary.

The explicit WrittenProfile selects trusted FAT, reader and payload
digests in the shared exercise and replay. Keyboard and ordinary SSH
stay diagnostic. The existing keyboard_targets API remains available.
Replay checks receipt consistency and raster content. It cannot prove
the provenance of a mutable archive or independently repeat the writes.

* Initially a control kit in diagnostic mode failed with a generic SSH
  command error (wrong-mode). Check the menu before probing installed
  binaries. Both [directions](wrong-final/result.json) now [fail](reversed/result.json)
  before selection, including an inherited AOS_PI_CONTROL=1.
* The ordinary reader on the control disk [failed](wrong-reader/result.json)
  after live SSH checks. Both exchanged archive profiles failed.
  The new management test also substitutes individual digests and
  forges both authority labels together.
* The [ordinary SSH](diagnostic/result.json) and [keyboard](keyboard.json)
  paths passed. [Replay from Git export](replay.gz) passed.
  The management binary passed 79 with 99 ignored. The focused xtask
  host suite passed 757 with 216 ignored. Run separately with
  `cargo test --locked --offline -p xtask --test management` and
  `make GUEST_OS=none -j4 test-host`.
