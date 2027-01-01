# Local keyboard USB installer for diagnostic disks

[Criteria](criteria.txt) · [Build identities](identities) · [Tool versions](versions) ·
[Disk receipt](provision.json) · [Physical work](https://github.com/jordanhubbard/agentos/issues/468)

Boot the 128 MiB setup image on **x86-64 UEFI**. The Linux service
environment can prepare either a PC99 or a Pi 5B diagnostic disk.
The Pi is a destination only. Neither diagnostic includes a resident
management service or cluster installation. No physical boot or write,
Secure Boot, firmware compatibility, storage durability or seL4 behavior
is established here. No release redistribution review is implied.

## Build and rehearse without physical devices

Use the [full disk recipe](../../dec31/usb-full/) with the exact capacities
below. Set MGMT_DEPS and USB_MODULE as in [USB prerequisites](../../dec31/usb-ssh/).
Use the [pinned HID files](../../../../tools/management/menu-modules.sha256)
in the matching kernel module tree. Install GRUB x86 EFI tools, gdisk,
dosfstools, mtools, cpio, jq, KVM, QEMU and OVMF. Work in a trusted
private directory. Use a fresh output location and the original trusted
provision receipt. This test expects the full decimal byte sizes.

    set -eu
    umask 077
    unset MGMT_PUB PC99_BYTES PI5B_BYTES
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export BOOT_DISKS="$provision/boot-disks" BOOT_RECEIPT="$provision/result.json"
    jq -e '.passed and .evidence.pc99.bytes == 8000000000 and .evidence.pi5b.bytes == 16000000000' "$BOOT_RECEIPT"
    export PC99_SHA256=$(jq -r .evidence.pc99.sha256 "$BOOT_RECEIPT")
    export PI5B_SHA256=$(jq -r .evidence.pi5b.sha256 "$BOOT_RECEIPT")
    work=$(mktemp -d)
    export INSTALLER_OUT="$work/setup" MGMT_RESULT="$work/keyboard"
    make GUEST_OS=none installer-usb-local
    (cd "$INSTALLER_OUT" && sha256sum -c SHA256SUMS)
    export INSTALLER_SHA256=$(cut -d' ' -f1 "$INSTALLER_OUT/SHA256SUMS")
    make GUEST_OS=none test-installer-local
    jq -e .passed "$MGMT_RESULT/result.json"

Retain the image hash independently. Rebuilds can change GPT identities,
timestamps and hashes. The checksum file does not authenticate the build.
The test extracts BOOTX64.EFI from the actual FAT partition, compares
it with the build, locates and byte-compares the uncompressed initrd,
and checks its [complete path list](../../../../tools/management/local.files).
This checks packaging consistency under trusted build inputs. A path
list cannot establish the provenance or behavior of arbitrary binaries.

Use a trusted display and local USB keyboard. Choose 1 for PC or 2 for
Pi. Enter cancels at target selection. Type only a listed whole path.
Wait for the serial and digest, verify both and respond only to the
fresh prompt. Wait for full verification. Choose p at the menu to power
off. Read the [writer restrictions, approval and recovery procedure](../../../../tools/media-writer/)
before contemplating any physical operation. Real drives commonly have
different capacities and need new matching archives. Keep the separate
[SSH variant](../../dec31/usb-fresh/) private because it has a host key.

## Test interpretation

[Harness](../../../../xtask/tests/management/local.rs) uses one KVM
q35 VM with OVMF, no NIC, a read-only boot USB drive, xHCI keyboard
and two freshly created regular files as removable USB targets. QMP
injects individual key events, records screenshots and samples disk
counters. Fixed waits precede confirmation. Slower hosts or a different
USB enumeration order can fail this test. The menu and confirmations
need visual review. The automated test checks zero bytes written to
each selected target after cancelling, uses three disk lengths of reads
and positive writes as a progress indication, requests menu poweroff,
requires clean QEMU exit and independently compares both complete target
hashes and the setup hash on the host. The timeout is 600 seconds.
Screens or traffic counters alone cannot pass the test.

The [first run](first/result.json) failed. The [screen](first/confirm-pc99.png)
shows the writer could not load libz.so.1 after separating SSH libraries.
The PC target received zero writes. The harness timed out at the first
disk and skipped the Pi. Restored libz for the writer. The new path
check [rejects that original build](no-zlib.gz) before boot. Both the
local build with an operator key and the enrolled build without one
failed before creating any output directory (bad-key and bad-private).

The [private SSH regression](private.json) used the smaller 136315392
and 251659776 byte fixtures with test-installer-usb. The management
integration binary passed 25 tests with 30 ignored. The host suite
passed including 718 xtask library tests with 195 ignored. Logs are
gzip files with sibling exit records. Run the following in addition
to the local test, using the [SSH fixture setup](../../dec31/usb-fresh/)
for the last command.

    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    MGMT_RESULT="$(mktemp -d)/private" make GUEST_OS=none test-installer-usb

## Final QEMU run

[Result](result.json) · [Menu](menu.png) · [PC prompt](confirm-pc99.png) ·
[Pi prompt](confirm-pi5b.png) · [Both verified messages](verified-pi5b.png)

The keyboard run passed in 198.59 s including boot, deliberate waits,
cancellations, writes, shutdown and independent hashing. Each selected
disk had zero written bytes after cancellation. Both complete target
hashes matched the original receipt. The setup hash was unchanged.
This is an installation workflow measurement with fixed delays.
