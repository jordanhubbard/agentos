# Build the local keyboard installer from one host menu

[Criteria](criteria.txt) · [Starting revision](base) · [Hardware gate](https://github.com/jordanhubbard/agentos/issues/468)

On a trusted Linux management machine use the [keyboard prerequisites](../usb-local/)
including KVM, OVMF, USB_MODULE and MGMT_DEPS. Use absolute input paths.
Follow the [standalone builds](../rebuilt-menu/) for pc and pi below.
Alternatively set PAIR_INPUT to an existing validated pair and unset
both rebuild variables. Allow space for multiple full-sized copies.
Keep scratch, evidence and transfer files private.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
unset PAIR_INPUT MGMT_PUB INSTALLER_PRIVATE_EXPORT
export PC_REBUILT="$pc/build/agentos-pc99.raw"
export PI_REBUILT="$pi/build/pi.raw"
make GUEST_OS=none install-media
```

1. Prepare both diagnostic images only.
2. Also build a 128 MiB x86-64 UEFI keyboard setup image and a private transfer.
3. Size setup for a separate USB drive. Above 128 MiB the menu rebuilds
   the GPT and repeats the virtual installation with this fitted image.
   Use the verified installer path and hash in result.json. The transfer
   now contains the [selected, rehearsed setup](../../jan02/menu-transfer-boot/).
   Only base_transfer retains the original 128 MiB setup.

Enter exact decimal byte counts aligned to 512 bytes for HP (minimum
66 MiB), Pi 5B (96 MiB), then setup if prompted (128 MiB). Each limit
tops out at 128 GiB. Type BUILD after checking the review or cancel.
No physical devices are opened. Do not pad an image. Protect the original
receipts independently. Digests alone cannot authenticate the publisher.

The host composes existing stages. The new summary appears under
_build/evidence/keyboard-* only after all steps succeed. Failures retain
logs and may leave partial files. Discard those outputs. The menu checks
the current child report against its saved receipt and reviewed sizes.
This assumes trusted tools, directories and account. SSH enrollment
is separate. A hosted [Daemonarchy renderer](../sdk-display/) would
still need an independent confirmation and transport boundary. See the
[full dashboard compatibility test](../../jan02/daemonarchy-installer/).

## Reproduction and observations

```sh
e=docs/qualification/jan01/keyboard-menu
make GUEST_OS=none test-rebuilt-menu
make GUEST_OS=none install-media < "$e/disks-answers"
make GUEST_OS=none install-media < "$e/fitted-answers"
# With either input layout
make GUEST_OS=none test-keyboard-menu
USB_MODULE="$PWD/$e/answers" make GUEST_OS=none install-media < "$e/answers" # expect failure
cargo test --locked --offline -p xtask --lib -- install_menu::
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

* [Option 1](disks.gz) and both standalone selector tests passed.
  [Option 2](menu/result.json) passed with PAIR_INPUT and deliberately
  stale destinations, sizes and hashes. The unused directory stayed empty.
  The [keyboard report](menu/keyboard.json) records zero bytes written
  on both cancellations and full target digests after confirmation.
* [Before](before.gz) rejected option 2. Missing USB_MODULE and absent
  MGMT_DEPS stopped setup. A [bad USB module](failure/installer-usb-local.stderr.gz)
  failed the checksum after provisioning with no summary or keyboard run.
  The earlier broken.gz captured a compile error during a concurrent
  signature edit. live.gz predates the fitted option. Each .rc records
  the original status. Image hashes can differ across rebuilds.
* Host suite passed with 732 Rust tests and 206 ignored. Management
  passed 38 with 59 ignored. The explicit menu suite passed both tests.
  These are QEMU virtual USB and host results. Provisioning checks PC
  display and serial and reads Pi files. No Pi execution, physical boot,
  installed SSH environment, operational cluster or OS release is claimed.
* [Option 3](fitted/result.json) used both standalone builds and a
  268435968-byte setup drive. [Base](fitted/keyboard.json) and
  [fitted](fitted/fit.json) target rows matched exactly, including both
  cancellation counters and hashes. See [PC](fitted/verified-pc99.png)
  and [Pi](fitted/verified-pi5b.png). The base FAT build warned about
  the explicit filesystem block count. The [partition](fitted/disk.json)
  spans 258048 sectors starting at 2048. The [GPT check](fitted/gpt)
  passed and cmp found identical EFI bytes. To repeat from the printed
  build directory run the following.

```sh
sha256sum installer-fitted.raw
sgdisk -v installer-fitted.raw
sfdisk --json installer-fitted.raw
cmp -i 1048576:1048576 -n 132120576 setup/installer.raw installer-fitted.raw
```
