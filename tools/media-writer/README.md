# Write diagnostic media from Linux

This experimental **post-0.10** tool runs on a separate, trusted Linux
management machine. It can write a blank, removable USB drive for the
HP or a blank card in a USB reader for the Pi 5B. Only the
[QEMU path](../../docs/qualification/dec31/usb-installer/) has been tested.
The resulting disks run board diagnostics. They do not install a resident
management OS, provide SSH by themselves or join a cluster.

For the private compact QEMU kit, [rebuild and compare the three C
programs](../../docs/qualification/jan01/writer-rebuild/) with
`make GUEST_OS=none export-writer-rehearsal`. Use that exact transfer
and the independent manifest pin in the procedure. The older fitted
readback archive is version-specific to ad50ff93c. Do not combine
its setup disk with newer source pins.

For the reviewed 8 GB setup, 8 GB PC and 16 GB Pi diagnostic transfer,
follow the [fitted inventory](../../docs/qualification/jan01/fitted-inventory/)
and use `make GUEST_OS=none export-fitted-rehearsal`. Both private
exporters accept an optional `REHEARSAL_SHA256` from an independent,
trusted build. This checks the entire rebuilt private.tar before it
leaves scratch. Keep `TRANSFER_SHA256` set to the approved input
manifest digest. The two hashes serve different purposes.
See [cross-checkout results](../../docs/qualification/jan01/verified-media/).

Build as an ordinary user with Linux headers, OpenSSL and libzstd development files
using `make GUEST_OS=none media-writer`. Use the
[image menu](../../docs/qualification/dec31/install-menu/) to generate a
pair sized to the exact target byte counts. Retain the trusted original
result.json separately. Match board, size, digest and actual media
inventory before committing to an operation. The digest detects copy
errors. It cannot authenticate an untrusted receipt.

Run `make GUEST_OS=none install-media` with the
[keyboard menu prerequisites](../../docs/qualification/jan01/keyboard-menu/).
Choose 1 for just the two images, 2 to include a 128 MiB installer, or
3 to fit the installer to a separate setup drive. Enter the target byte
counts first, then the setup drive size for choice 3. Review and type
`BUILD`. Use the printed verified installer path and digest. The private
transfer always contains the base image, even when the verified setup
image is larger. All three choices create regular files only.

For [private SSH setup](../../docs/qualification/jan01/ssh-menu/), choose
4 and confirm with `BUILD SSH`. This creates a new operator key and a
separate fitted setup image under SSH_MENU_OUT. Anyone with the key
has administrative access to that installer. Keep the entire directory
private. The HP and Pi diagnostic disks do not contain an SSH service.
The [monitored rehearsal](../../docs/qualification/jan01/ssh-monitor/)
keeps the separate management station online through PC USB handoff and
checks both display and Arm virt serial capture. This adds QEMU test
time and requires the independent Arm virt inputs even for a PC boot.

For keyboard operation from a dedicated x86-64 UEFI machine, see the
[local USB build and QEMU rehearsal](../../docs/qualification/jan01/usb-local/).
It prepares either diagnostic disk and contains no SSH credentials. Keep
[SSH installer media](../../docs/qualification/dec31/usb-fresh/) private.

For a [private portable transfer](../../docs/qualification/jan01/usb-transfer/),
use `make GUEST_OS=none installer-transfer` after testing the local build.

On a second Linux operator machine, use the [standalone receiver](../../docs/qualification/jan01/media-unpack/)
to verify or extract one image without the checkout. Build it on the
trusted host with `make GUEST_OS=none media-unpack`. Deliver the tool and
transfer directory privately. Authenticate the tool and manifest separately.
This receiver handles the keyboard-only base setup, PC99 and Pi 5B files.
It does not extract a fitted setup disk or enrolled SSH environment.
For the standard keyboard kit, [inventory the board and installer contents](../../docs/qualification/jan01/usb-board/) with `make GUEST_OS=none inventory-installer-transfer`.
The [Ubuntu source collection](../../docs/qualification/jan01/usb-sources/)
records the exact snapshot versions and separate offline verification steps.
Use [the offline notice export](../../docs/qualification/jan02/installer-notices/)
to review those nine packages alongside their referenced common texts.
For the Pi payload, [export and rebuild the private source kit](../../docs/qualification/jan01/usb-rebuild/)
and [review the pinned notices and SDK source candidates](../../docs/qualification/jan02/pi-notices/).
For PC99, [rebuild and boot the private diagnostic payload](../../docs/qualification/jan01/usb-pcbuild/).
Use [both standalone rebuilds with the media menu](../../docs/qualification/jan01/rebuilt-menu/)
by setting PC_REBUILT and PI_REBUILT instead of PAIR_INPUT. Keep
virtboot/u-boot.bin under the Pi build directory. For this exact keyboard
kit use `make GUEST_OS=none inventory-rebuilt-transfer`.
The separate `fit-installer-transfer` command makes a new regular setup
image for a measured USB capacity and tests it with both virtual targets.
The base setup disk is exactly 128 MiB. Padding a raw file leaves the
backup GPT in the wrong location. Keep setup and target sizes distinct.

For private SSH management use the [separate rotation and fitting procedure](../../docs/qualification/jan01/usb-ssh-fit/).
It exercises the old and replacement enrollments, verifies the new console
path and checks reboot behavior before publishing a private regular file.
Protect the raw image as a server private key. Removing authorized_keys
from RAM lasts only until reboot.
For a dedicated station monitoring both targets, see the
[two-adapter procedure](../../docs/qualification/jan01/usb-two-tty/).
Its USB serial collectors are receive-only. Physical console availability
on the HP and Pi must still be checked.
The [no-COM rehearsal](../../docs/qualification/jan01/usb-no-com/) covers
keyboard and SSH setup followed by a separate USB PC boot with a VGA
diagnostic pattern. Setup SSH ends when the installer powers down.
The [separate station rehearsal](../../docs/qualification/jan01/usb-stay/)
keeps the manager running during PC boot and tests a display capture
path over SSH. It requires a separate trusted display source. The
[first-screen check](../../docs/qualification/jan01/usb-first/) compares
both snapshots to the independent initial PC diagnostic screen.
The [combined rehearsal](../../docs/qualification/jan01/usb-combined/)
keeps the Arm serial collector alive across PC display removal.

On the setup menu, press **i** to [inspect removable USB disks](../../docs/qualification/jan01/usb-inventory/)
and obtain exact byte counts even without a matching archive. Each board
selection records the Linux disk sequence before prompting for a path.
After unplugging a drive or changing a card, cancel and start over.
An adapter serial or sequence cannot reliably identify the inserted card.

For an optional [standalone Linux writer](WRITER.md), use
`make GUEST_OS=none export-setup-writer PRIVATE_OUT="$private/kit"`
with an existing private parent. Follow the [keyboard USB rehearsal](../../docs/qualification/jan02/keyboard-usb-chain/)
for prerequisites, archive checks and QEMU validation.

## Physical operation boundary

**No physical operation is approved here.** Before any write, record the
exact device path, USB serial, reader and card identity, capacity, board,
receipt digest, expected data loss and recovery method. Confirm no mounts,
holders or other writers and obtain authorization for the specific command.
Only after approval, the command template in a trusted administrative
terminal is

    _build/tools/agentos-write IMAGE.raw TRUSTED_RAW_SHA256 /dev/sdX

Use a Linux host with trusted sysfs and BLKGETDISKSEQ. Use a whole,
all-zero disk on 512-byte logical sectors and a stable USB connection.
Fixed disks, partitions, larger or smaller targets, unrecognized serial
strings and nonblank disks are refused. A reader serial may identify only
the adapter. Do not hot-swap cards or depend on serials as authentication.
A remote administrator with root already has unrestricted write access.
Use a dedicated, authenticated management connection with a PTY.
Keep stdin and stdout on the same Linux terminal. The writer compares
the terminal device numbers using TIOCGDEV and refuses redirected
output and split terminals. See the [QEMU checks](../../docs/qualification/jan01/writer-display/).

Wait for the writer to display the target, digest and confirmation prompt.
It discards input already queued on the terminal before that prompt.
Do not paste multiple responses together. Delayed input can still arrive
after the queue is cleared. This check cannot prove a person saw the
prompt or defend against a malicious terminal or administrator.
See the [SSH and console tests](../../docs/qualification/dec31/usb-fresh/).

Keep the source image unchanged. For a raw file, the writer records the
first 4096 bytes and SHA-256 of each MiB during the trusted digest pass.
It checks each buffer against that index before using or skipping it.
The index costs at most 4 MiB for a 128 GiB disk. A source mismatch
stops before the affected block is written. Earlier blocks may already
be on the device. See the [source change test](../../docs/qualification/jan01/writer-source/).
Compressed inputs use a sealed sparse image instead.

Press Enter to cancel or explicitly confirm the displayed USB serial.
After confirmation the writer checks the entire disk for zeros, copies
nonzero chunks, flushes and reads the body back with a prospective header,
then writes the first 4096 bytes, flushes and checks the full SHA-256.
This consumes the whole disk. The backup GPT can be visible before the
primary header. Neither this order nor cache invalidation guarantees
power-loss atomicity or persistence. Preserve an independent backup and a
known-good boot device. On failure keep the target offline, save logs,
boot from the known-good device and perform any restoration or erasure
under a separate authorization. The tool cannot resume a partial write.

## Recheck after reconnecting

Build the separate host verifier with `make GUEST_OS=none media-readback`.
Follow the [read-only procedure](../../docs/qualification/jan01/media-readback/OPERATOR.md)
with the role-specific raw hash and fresh device inventory. The setup and
PC disks can be the same size. A successful immediate readback in the
writer does not establish that a later disk is the intended one.

## Compressed diagnostic disks

The [full-size SSH lab](../../docs/qualification/dec31/usb-full/) uses
the same command with `--zstd IMAGE.raw.zst` in place of `IMAGE.raw`.
Supply the **raw** disk SHA-256. Check the compressed transfer separately
against archive_sha256 in the trusted receipt. All target restrictions,
explicit approval and confirmation still apply.

Use a single frame of at most 16 MiB with an 8 MiB maximum window and
declared, sector-aligned output from 66 MiB through 128 GiB. The Linux
writer decodes into a sparse memfd, charges each nonzero 1 MiB chunk
(or shorter final chunk) against a 128 MiB staging limit, seals the file
against writes and resize, and hashes its full length before opening
the target. This bounds stored payload, not total RAM or elapsed time.
Budget for full-length reads even when the upload is tiny.
