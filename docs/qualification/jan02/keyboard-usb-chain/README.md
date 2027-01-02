# Prepare a keyboard installer on a host without a checkout

[Acceptance](criteria.txt) · [Prerequisites and pins](versions) · [Private archive hashes](archives.sha256) · [Hardware gate](https://github.com/jordanhubbard/agentos/issues/468)

The operator can now receive a separate [USB writer](../../../../tools/media-writer/WRITER.md)
alongside the [keyboard preparation archive](../preparation-kit/).
No writer executable was added to the [read-only host tools](contents).
The keyboard image contains its own installer and writer. The optional
host writer is a general whole-disk tool. It verifies a supplied digest
and asks for terminal confirmation. An operator must independently
check the role, intended disk and authorization.

## Builder

Use the [previous procedure](../preparation-kit/) for MENU_DIR,
MENU_SHA256, trusted parents, first-party build dependencies and
compatible Linux host libraries. Also provide libzstd development
files and binutils. Use separate private directories.

```sh
set -eu
umask 077
dest=$(mktemp -d)
PRIVATE_OUT="$dest/keyboard" make GUEST_OS=none export-keyboard-preparation
PRIVATE_OUT="$dest/kit" make GUEST_OS=none export-setup-writer
(cd "$dest" && sha256sum keyboard/keyboard.tar kit/writer.tar)
```

Keep the two printed digests independently. Send the writer only to
a trusted preparation host. Authenticate the digest of each received
archive before extracting into its own fresh private directory.
Check SHA256SUMS inside each. Follow KEYBOARD.md to recover setup.raw
and WRITER.md for the separate physical operation boundary. Never use
the synthetic capacities in this test on hardware. No device operations
are authorized by these commands.

[Keyboard export](kit.gz) and [writer export](repeat.gz) were checked
against the [keyboard inventory](keyboard.sha256) and [writer inventory](writer.sha256).
The [receiver](receive.json) ran in a separate directory with only
PATH and TMPDIR supplied. Its media decoder, readback helper, transfer
files and extracted setup matched those used below. A second writer
archive compared identical. Rebuilding writer.c with the documented
flags and stripping the executable also reproduced the tested binary.
An [existing output](existing.gz) was refused without changing its archive.

## Rehearsal

Use the [keyboard build](../installer-drivers/keyboard.json) or your
own equivalent reviewed option 3 result on the original builder. Set
MGMT_DEPS, USB_KERNEL and USB_MODULE as in the [preparation test](../preparation-kit/).
Set PI_READER to the matching Arm virt U-Boot reader and menu to the
absolute result.json path. Retain all referenced directories. Use
absolute paths for the nested tests, KVM, OVMF and QEMU on Linux.
The sender and receiver tests used one host.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
unset KEYBOARD_ARCHIVE AOS_MENU_KEYS MGMT_PUB INSTALLER_PRIVATE_EXPORT
export TRANSFER_DIR=$(jq -er .transfer.directory "$menu")
export TRANSFER_SHA256=$(jq -er .transfer.manifest_sha256 "$menu")
export BOOT_RECEIPT=$(jq -er .provision "$menu")
export SETUP_BYTES=$(jq -er .setup_bytes "$menu")
export PC99_BYTES=$(jq -er .pc99_bytes "$menu")
export PI5B_BYTES=$(jq -er .pi5b_bytes "$menu")
make GUEST_OS=none test-keyboard-usb-install
```

The [missing target](before.gz) was added to the existing USB rehearsal.
The [first run](run.gz) failed before QEMU because Make passed the
compiler variable through to the shell. Fixing that expansion allowed
the test to run. The initrd uses the stripped exported writer and
the preparation archive's readback binary. For the 268435968-byte
fixture, the test init reconstructs a sparse source from the prefix
and GPT tail. The writer checks its full digest before opening the
disposable target. The host compares every byte after shutdown.

A second Linux VM with no source image in its initrd inspected the
[written disk](keyboard.gz) and verified it [read-only](readback-keyboard.gz).
A third [rejected last-sector corruption](readback-damaged.gz).
The next test verifies the entire original transfer without extracting
another setup from it. It copies the good USB backing file to private
scratch and checks it against the verified setup digest before boot.
With byte zero replaced by x in a separate copy, the [challenge](bad.gz)
failed before creating the keyboard VM. To repeat, set KEYBOARD_USB_RAW
to the modified regular file, TRANSFER_SETUP_BYTES to SETUP_BYTES and
MGMT_RESULT to a new path, then run
`make GUEST_OS=none test-installer-usb-targets`.

## Results

The [complete rehearsal](final.gz) passed [four checks](results.jsonl).
The [menu](menu.png) processed two cancellations with [zero bytes
written](written.json), then confirmed [PC99](verified-pc99.png) and
[Pi 5B](verified-pi5b.png). The full disk hashes after shutdown matched
the receiver and remained unchanged through [target verification](targets.json).
The [PC serial](desktop-port.serial.gz), [first frame](desktop-port.ppm.gz)
and [USB frame](desktop-usb.ppm.gz) cover two QEMU boots. The
[Arm reader](pi-reader.log.gz) read and hashed the Pi payload under
QEMU virt without executing it. See also [target events](events.jsonl).

The [ordinary writer suite](writer.gz) passed [18 checks](writer.jsonl).
The separate [private SSH installer](ssh.gz) passed [five checks](ssh.jsonl)
including its debug session. Use the [option 4 procedure](../ssh-usb-chain/)
in a separate shell. No keys are in either keyboard archive.

```sh
TRANSFER_SETUP_BYTES="$SETUP_BYTES" make GUEST_OS=none verify-installer-transfer
BOOT_DISKS=/absolute/path/to/compact/diagnostics make GUEST_OS=none test-media-writer
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)/host"
```

[Transfer verification](verify.gz) passed. The [management suite](unit.gz)
passed 93 tests with 126 ignored and [host checks](host.gz) passed
including 771 xtask library tests with 221 ignored.

This establishes diagnostic preparation and QEMU installation on a
single Linux host. It establishes no physical write, power-loss
durability, Pi execution, production trust, resident SSH, cluster
deployment or public redistribution clearance.
