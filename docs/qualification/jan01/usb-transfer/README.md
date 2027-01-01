# Private setup media for PC99 and Raspberry Pi 5B

[Acceptance](criteria.txt) · [Production](../../../../xtask/src/qualification/provision/transfer.rs) ·
[Consumer](../../../../xtask/tests/management/local.rs) · [Physical gate](https://github.com/jordanhubbard/agentos/issues/468)

The transfer directory contains only a manifest and three Zstandard
frames. The x86-64 UEFI setup disk runs a keyboard menu on Linux and
writes a selected diagnostic image to a separate, blank removable USB
drive. The Pi disk is intended for a card via a USB reader. The PC and Pi
archives are also provided individually. The setup disk contains both.
The package has no SSH enrollment, keys, provision report or workstation
directory tree. Keep the separately [enrolled service](../../dec31/usb-boot/)
private. Neither target provides an installed cluster or persistent SSH.
These are diagnostic binaries for private testing, outside the published
0.10.0 release.

The menu requires exact byte counts. The [standard pair](media.json)
requires 8,000,000,000 and 16,000,000,000 bytes on 512-byte logical
sectors. A drive marketed as 8 GB or 16 GB may differ. Use inventory
before requesting any write. Follow the [fitted capacity procedure](../../dec31/usb-capacity/)
for unmatched media. Never truncate, extend or repartition the images.
A real write still requires approval of the exact operation, device,
expected loss and [recovery](../../../../tools/media-writer/).

## Produce and transfer

Use the [local setup prerequisites and keyboard test](../usb-inventory/).
Keep INSTALLER_OUT, BOOT_RECEIPT, INSTALLER_SHA256 and MGMT_RESULT pointing
at the matching local build and test. No public or private key is needed.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    make GUEST_OS=none installer-transfer

Use the printed evidence directory as result. Require passed=true.
Copy only the directory identified by .evidence.transfer.directory.
Save .evidence.transfer.manifest_sha256 independently in a trusted
channel. The digest is a consistency check. Anyone able to replace both
the pin and files can substitute arbitrary images. Do not trust an
unverified manifest to supply the pin or the expected device sizes.

## Verify on another operator host

Use this source revision and the Linux host toolchain with cached Cargo
dependencies and sha256sum. Set TRANSFER_DIR to the received directory,
TRANSFER_SHA256 to the trusted digest. No original build inputs are used.
Leave PC99_BYTES and PI5B_BYTES unset for the standard pair or set both
to the independently chosen exact capacities. The small test used
136315392 and 251659776. The setup output parent must be private and
owned by the operator. All commands below use regular files.

    umask 077
    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    work=$(mktemp -d)
    make GUEST_OS=none verify-installer-transfer
    TRANSFER_RAW="$work/installer.raw" make GUEST_OS=none unpack-installer-transfer
    MGMT_RESULT="$work/keyboard" make GUEST_OS=none test-installer-transfer

Unpack and test independently repeat verification. Input files are
bounded and staged before use. Both target streams are decompressed
through sha256sum. Only the setup disk is materialized by unpack. It is
published without replacing any existing name. A directory sync error
may leave a published file, so inspect any failure before retrying.
Test uses the same setup bytes and disposable, sparse QEMU USB disks.
It requires KVM, OVMF and QEMU as for the original keyboard test.

## Evidence boundaries

The [first export](initial-kit.json) and [second export](package2.json)
were identical across all four files. The second additionally compared
both archives and their capacity and hash records with the initrd inside
the checked EFI image. A [mixed initrd](mixed.json) injected into the
internal packaging command failed before publication. The Make wrapper
also checks the EFI against FAT, the embedded initrd and file allowlist.
Use the wrapper for real builds. Only trusted, stable build inputs are
supported. The packaging checks do not authenticate arbitrary EFI code.

Seven receiver tests required failure before VM launch. Each used a fresh
MGMT_RESULT with only a negative result.json afterward. Reproduce on a
private copy of the standard transfer.

| Mutation | Recorded refusal |
|---|---|
| Append a newline to media.json with the original pin | [manifest](changed-manifest.json) |
| Add host.pub | [extra file](extra.json) |
| Replace Pi archive with FIFO or symlink | [FIFO](fifo.json), [symlink](symlink.json) |
| Append one byte to Pi archive | [hash](changed-pi.json) |
| Also recompute the packed digest and manifest pin | [framing](trailing-frame.json) |
| On a fresh copy substitute the setup raw digest for PC99 and repin the manifest | [decoded digest](raw-mismatch.json) |

The [host package versions](components.tsv) list package, binary version,
source package and source version. [Hashes](embedded.sha256) cover setup
artifacts and selected initrd members. Extracted BusyBox, loader and
libraries matched the host files. The four drivers matched the decompressed
host modules. The Linux image matched the staged linux-signed deb.
GRUB versions identify host tools and inputs. This is a partial provenance
record. The two board payloads, complete corresponding sources, notices
and redistribution review remain separate before public distribution.

## Run notes

The [fitted keyboard test](small/result.json) passed through the new
Make target, including both cancellations, full image verification and
power-off. The independent [rehearsal](rehearse.json) used the standard
transfer folder as BOOT_DISKS with the original trusted BOOT_RECEIPT and
PAIR_INPUT for reader firmware. Repeat with
`make GUEST_OS=none qualification-rehearse`. It checked both whole disk
hashes and partition layouts, exercised the PC99 desktop and USB paths
in QEMU and read the Pi payload using separate reader firmware. **It did
not execute the Pi payload.** See [events](events.gz).

The unmodified installer-local-kit invocation passed. The management
test suite passed 28 with 39 ignored. The first host run rejected an
evidence filename reserved for JavaScript packages. Renaming the receipt
to initial-kit.json fixed that policy violation. The repeat of
`make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"` passed,
including 718 xtask library tests with 195 ignored. No kernel, device
driver, firmware, installer or management image code changed.

The [standard transfer boot](full/result.json) ran before addition of
the optional unpack command, exclusive output test and producer-side
initrd comparison. No changes to the boot scenario followed. The outer
shell exited 143 during the Pi stage. Its original cargo child and QEMU
process were still running under the timeout. The [same harness](full/harness.gz)
finished successfully in 225.70 seconds, including independent target
hashes. QEMU, the timeout process and private scratch were gone afterward.
The outer exit remains a failure. No second boot was substituted.
The [PC](full/verified-pc99.png) and [Pi](full/verified-pi5b.png) captures
both show the full disk verification message. The separate unpack and
verify Make commands passed on a private copy. The published regular
setup file matched the original raw disk byte for byte.

The default-sized run used the original host toolchain from
[USB setup](../../dec31/usb-ssh/versions). For both transfer runs the
installer was attached as a read-only USB disk on QEMU q35 KVM, OVMF,
1536 MiB, no NIC, with a USB keyboard and two private writable disk files.
Negative and component logs use the corresponding basename with .gz
and .rc suffixes. The negative exit codes are expected.

## Fit the setup USB drive

[Criteria](fit-criteria.txt) · [Implementation](../../../../xtask/tests/management/fit_setup.rs)

There are **three** capacities. SETUP_BYTES configures the drive from
which the operator boots the installer. PC99_BYTES and PI5B_BYTES must
still match the two target images in the transfer. With the transfer
variables above and a fresh private work directory, an example for
a simulated 1,000,000,000 byte setup drive is

    export SETUP_BYTES=1000000000
    TRANSFER_RAW="$work/fitted.raw" MGMT_RESULT="$work/fitted-test" \
        make GUEST_OS=none fit-installer-transfer
    jq -e '.passed and .physical == false' "$work/fitted-test/result.json"
    sha256sum "$work/fitted.raw"

Compare that checksum with .installer in the new receipt. It will differ
from .source, the 128 MiB base image. The new tables carry fresh GPT IDs.
Keep the new digest independently. Never pass a physical destination to
these commands. They require a new regular file in a private directory
on a filesystem supporting hard links. Short paths are recommended for
QEMU sockets. The candidate stays private until the keyboard test and
full hashes pass. An interrupted run can leave private scratch. A failure
after publication may leave the file, so inspect it before retrying.

In addition to the keyboard prerequisites, use sgdisk, sfdisk and GNU
cmp. The permitted size range is 128 MiB through 128 GiB in multiples
of 512. Only the tested sizes below have end-to-end evidence. Build
both GPTs from scratch and copy only the unchanged 126 MiB EFI partition
starting at sector 2048. Check GPT integrity, exact geometry, partition
type and bytes, then boot the resulting image as the read-only QEMU USB
source. This leaves the physical writer's exact-capacity rule intact.

A deliberately corrupted backup GPT demonstrated why checking the exit
status and looking for a success phrase is insufficient. sgdisk reconstructed
the backup in memory and printed a clean verdict after warnings. The
[original check](corrupt-before.gz) accepted it, failing the regression.
The [corrected check](corrupt-after.gz) requires empty stderr and a clean
verdict at the start of stdout. Reproduce on throwaway regular files with

    cargo test --locked --offline -p xtask --test management -- \
        --ignored --exact local::fit_setup::corrupt_backup

Both the [initial fit](fitted/before.json) and [strict repeat](fitted/result.json)
used a 1,000,000,000 byte setup disk and the two small diagnostic targets.
The latter passed in 67.80 seconds. After publication the setup SHA-256
matched the receipt. [Layout](fitted/layout.json) and [GPT verification](fitted/gpt.txt)
were independently repeated. The following Bash checks also passed with
base pointing at the original small-pair 128 MiB installer.raw and fitted
pointing at the published file.

    set -o pipefail
    cmp -i 1048576:1048576 -n 132120576 "$base" "$fitted"
    dd if="$fitted" bs=512 skip=262111 count=33 status=none | cmp -n 16896 - /dev/zero

An [existing output](existing.json) retained its original bytes and a
[non-sector size](unaligned.json) failed before boot. The final management
suite passed 29 with 41 ignored. The corruption test and live cases ran
separately. The host suite passed again with 718 xtask library tests.
No physical USB write, hardware install or power-loss result follows.

An independent [standard repeat](repeat/result.json) passed through the
[outer Make command](repeat.gz) in 216.10 seconds using the private
operator copy, with the original build environment variables unset.
It started after the original harness and timeout had exited. Both
cancellations recorded zero bytes written. Both disk digests matched.
The later setup fitting work adds a separate entry point.
