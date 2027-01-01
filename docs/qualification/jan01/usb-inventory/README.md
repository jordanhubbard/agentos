# USB inventory and disk replacement during setup

[Criteria](criteria.txt) · [Installer](../../../../tools/management/installer.c) ·
[Writer](../../../../tools/media-writer/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

## Before requesting a physical operation

On either the keyboard or the enrolled SSH menu, **i** lists supported
removable USB drives independently of the archive capacities. A separate
read-only open checks the sysfs observations against the Linux disk sequence,
capacity and USB ancestor of the descriptor. The inventory shows the
whole path, exact bytes, USB serial, sequence and a read-only flag where
applicable. No blank scan or write takes place. Some controllers report
fixed media, have unsupported serials or lack the required interfaces.
Absence from the list does not establish absence from the machine.

Record reader and card identities separately. Rebuild with the exact byte
counts using the [capacity procedure](../../dec31/usb-capacity/). A board
selection scans again and retains each matching disk sequence privately.
The writer checks that sequence on its exclusive descriptor before offering
confirmation. If the disk changed, start a fresh selection. Existing serial
confirmation, zero scan, body and header ordering and readback still apply.

The sequence belongs to one Linux boot. It cannot authenticate a device,
detect all swaps hidden by a card reader or protect against root. The raw
standalone writer has no prior menu selection. Its sequence checks still
start at its own open. Use trusted console access and do not exchange media
during setup. See [approval and recovery](../../../../tools/media-writer/)
before any physical operation. Neither a physical write nor boot was tested.

## Repeat in QEMU

Use [the local UEFI prerequisites](../usb-local/) and the
[private SSH prerequisites](../../dec31/usb-boot/). Supply BOOT_DISKS and
BOOT_RECEIPT for the original trusted pair. The small pair used
PC99_BYTES=136315392 and PI5B_BYTES=251659776, both exported.
For the standard 8 GB and 16 GB pair unset both variables.
Use a new private output directory for every invocation.

    set -eu
    umask 077
    unset MGMT_PUB INSTALLER_PRIVATE_EXPORT
    work=$(mktemp -d)
    export INSTALLER_OUT="$work/local"
    export PC99_SHA256=$(jq -r .evidence.pc99.sha256 "$BOOT_RECEIPT")
    export PI5B_SHA256=$(jq -r .evidence.pi5b.sha256 "$BOOT_RECEIPT")
    make GUEST_OS=none installer-usb-local
    export INSTALLER_SHA256=$(cut -d' ' -f1 "$INSTALLER_OUT/SHA256SUMS")
    MGMT_RESULT="$work/keyboard" make GUEST_OS=none test-installer-local
    MGMT_RESULT="$work/swap" make GUEST_OS=none test-installer-replace
    MGMT_RESULT="$work/private" make GUEST_OS=none test-installer-usb
    make GUEST_OS=none test-writer-archive
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The [keyboard test](../../../../xtask/tests/management/local.rs) accepts
the same two explicit capacities as SSH. The default pair keeps the
600 second outer limit. Custom sizes use a 4500 second outer watchdog.
The inner QMP budget and readback allowances grow for large images.
Only the recorded sizes have been exercised here. Slow hosts, changed
USB ordering or input arriving before a prompt can fail the test.
Inspect screenshots as well as result.json.

## Same-serial replacement

In the [SSH test](../../../../xtask/tests/management/usb_boot.rs), the local
operator selected PC. QEMU then removed the [listed](swap/selection)
third target, the guest observed its removal, and QEMU inserted another
drive with the same path, serial and capacity. Its [sequence](swap/replacement)
was 13 instead of 12. Keyboard input of the old path produced the
[refusal](swap/refused) before confirmation. The [new inventory](swap/inventory)
included both board drives, the replacement and read-only setup media.
Inspection with the wrong sequence or byte count failed. A fresh SSH
[selection](swap/fresh-cancel.gz) reached confirmation and cancelled.
Both substitute files compared entirely equal to zero after poweroff.
The other two drives passed verification. See [result](swap/result.json)
and the independent [normal private boot](private.json).

The [custom keyboard run](fitted/result.json) included the
[inventory](fitted/inventory.png), individual cancellations and two
successful writes with post-shutdown hashes. In a preliminary full-size
run the outer wrapper exited 143. The bounded child continued and
[reported success](interrupted/result.json) in 200.79 seconds. The
wrapper failure is retained. This was before adding the keyboard
inventory step. The cause of the signal is unknown.

For test-media-writer use a separate disposable 66/96 MiB provision
pair and set USB_KERNEL as in [the writer lab](../../dec31/usb-installer/).
All eight raw writer scenarios passed including a forced flush error,
nonblank media and wrong capacity. See writer.gz and archive.gz.

## Assemble a private kit

Keep the original trusted build directory and independent receipt.
Use the Make entry point so the local EFI and initrd file checks run
before packaging. The internal Rust command alone omits that prerequisite.

    MGMT_RESULT="$work/keyboard" make GUEST_OS=none installer-local-kit

Use the printed evidence directory as result. Retain the manifest digest
separately from the kit. These checksums detect changes and do not sign
the kit or authenticate the operator.

    jq -e '.passed and .evidence.diagnostic_only' "$result/result.json"
    digest=$(jq -r .evidence.manifest_sha256 "$result/result.json")
    (cd "$result/local-kit" && echo "$digest  SHA256SUMS" | sha256sum -c - && sha256sum -c SHA256SUMS)

The kit contains the raw x86-64 setup disk, PC99 and Pi 5B compressed
diagnostic disks, the original provision record and keyboard result.
The provision record can disclose local build paths. Keep this private.
No public redistribution approval, installed management service, cluster
membership or new native OS behavior is claimed. The test assumes a
trusted build account, trusted receipts and private stable directories.
File checks cannot defend against the build owner or malicious firmware.

[Custom kit](fitted/kit.json) checks passed. The following negative tests
each left no completed local-kit directory. Reproduce on private copies.

* Substitute the keyboard result for a different installer ([result](wrong-image.json)).
* Substitute the full BOOT_RECEIPT for the small build ([result](wrong-pair.json)).
* Set targets[1].cancel_wr_bytes to 1 in the keyboard result ([result](written.json)).
* Replace byte zero of rootfs/etc/pc99.zst with X ([result](damaged.json)).

A stray host.pub file and FIFO in place of installer.raw also failed the
Make prerequisite. Host regression passed with 718 xtask tests and 195
ignored. The management test binary passed 25 tests with 31 ignored.
The QEMU scenarios above run separately from these default suites.

Screen text in swap/ has trailing whitespace removed for review.
Sibling gzip files retain the exact captures.

## Standard pair

The [full run](full/result.json) passed in 207.88 seconds, including
[USB inventory](full/inventory.png), both cancellations, writes, readbacks,
[confirmation screens](full/verified-pi5b.png), menu shutdown and independent
8 GB and 16 GB hashes. The keyboard harness was running when the separate
kit packaging command was added. No change to the installed bytes followed.
The [kit](full/kit.json) passed [all checksum checks](full/SHA256SUMS)
after staging. Each decompressed stream also matched its expected raw
digest. Recheck from the kit directory in Bash with pipefail enabled.

    for board in pc99 pi5b; do
        expected=$(jq -r ".evidence.$board.sha256" provision.json)
        zstd -dc "agentos-$board.raw.zst" | sha256sum | grep -F "$expected"
    done
