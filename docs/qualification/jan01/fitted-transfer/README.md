# Transfer the rehearsed setup disk

[Operator procedure](OPERATOR.md) · [Criteria](criteria.txt) · [Starting source](base) · [Hardware scope](https://github.com/jordanhubbard/agentos/issues/468)

Menu option 3 previously reported a fitted raw disk but pointed operators
to the [base transfer](../keyboard-menu/fitted/result.json). Those files
differ in both size and GPT placement. The result now points to a separate
four-file transfer for the reviewed size. The original base package and
its manifest pin remain available under package and base_transfer.
Option 2 and option 3 at exactly 128 MiB retain schema 1. The SSH path
returns before transfer packaging.

A larger setup disk uses schema 2. The issuer starts with the pinned
base manifest and the same two target streams, compresses the fitted
file and decodes the new package against all three raw hashes before
publishing. The receiver requires an independent expected size, enforces
the schema and checks the declared frame length, full decoded length
and SHA-256 including the backup GPT. The packed setup limit remains
128 MiB. This is intended for the mostly zero-filled media generated
here. The receiver cannot establish QEMU execution from an untrusted
manifest. Authenticate the issuer, program and manifest separately.
Use trusted private local storage. No power-loss durability claim.

## Repeat on x86-64 Linux

Use the [keyboard prerequisites](../keyboard-menu/) with PAIR_INPUT,
MGMT_DEPS, USB_MODULE, mtools, gdisk, KVM and the same pinned firmware.
Use an unused private directory for each result. The answers below apply
only to disposable QEMU images. Set build to the new keyboard directory
printed by the menu.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    make GUEST_OS=none media-unpack test-media-unpack
    here=docs/qualification/jan01/fitted-transfer
    /usr/bin/timeout -k 15 700 make GUEST_OS=none install-media < "$here/answers"
    export PC99_BYTES=136315904 PI5B_BYTES=251660288 TRANSFER_SETUP_BYTES=268435968
    export TRANSFER_DIR=$(jq -er .transfer.directory "$build/result.json")
    export TRANSFER_SHA256=$(jq -er .transfer.manifest_sha256 "$build/result.json")
    work=$(mktemp -d)
    export MGMT_RESULT="$work/reboot" TRANSFER_RAW="$work/second.raw"
    _build/tools/agentos-media --setup-bytes "$TRANSFER_SETUP_BYTES" unpack \
        "$TRANSFER_DIR" "$TRANSFER_SHA256" "$PC99_BYTES" "$PI5B_BYTES" setup "$work/unpacked.raw"
    cmp "$work/unpacked.raw" "$build/installer-fitted.raw"
    sgdisk -v "$work/unpacked.raw"
    make GUEST_OS=none verify-installer-transfer unpack-installer-transfer
    cmp "$work/second.raw" "$build/installer-fitted.raw"
    make GUEST_OS=none test-installer-transfer

## Attempts and limits

The first two invocations (menu and menu2) received EOF through the
host's timeout wrapper. The absolute GNU timeout path passed a quit
probe. Direct piped answers reached provisioning. The first such build
(menu3) stopped at missing mmd. Adding the staged mtools directory to
PATH fixed it. The FAT builder warned about an explicit block count.
The menu4 build started before the change that clears inherited
TRANSFER_SETUP_BYTES for its base verification. That variable was
unset for the build. The operator must set it to verify a fitted package
using Make. The standalone receiver reads its size from the CLI only.

## Small run

The [menu](menu4.gz) completed. The [base](base-boot.json),
[fitted](fitted-boot.json) and [fresh boot](reboot.json) all reported
the same two target hashes and I/O counters. Both cancellations wrote
zero bytes on every boot. The latter two reports were byte-identical.
The [fresh boot](reboot.gz) used KVM, Q35, USB keyboard and two virtual
removable disks without a NIC or serial console. See [PC](verified-pc99.png)
and [Pi](verified-pi5b.png). This exercises writing and reading a Pi
image, without booting a Pi.

The [result](result.json) names separate [base](original.json) and
[fitted](fitted.json) manifests with identical target entries.
The [standalone](extract.gz), [Make](mgmtverify.gz) and [fresh private
archive](received.gz) extractions all compared equal to the 268435968-byte
fitted disk. [GPT](gpt.gz) and [layout](layout.gz) put the last usable
LBA at 524255. The archive test used a temporary directory, no checkout
and no executable search path. [Hashes](kit.sha256) identify the private
copy only. Neither executable nor media is published here.

The old transfer [still works](old.gz) at its base capacity. Both
[wrong default](wrong.gz) and [base supplied for fitted](refusedbase.gz)
failed before publication. [CLI tests](toolfinal.gz) also exercise wrong
schema, sizes, an invalid final target after valid setup, and existing
output. Host tests passed with [742 xtask library tests and 209 ignored](hostfinal.gz).
[Management](management.gz) passed 38 with 63 ignored. The ignored live
transfer boot was run separately. Four [menu tests](menufinal.gz) passed.
This change does not modify OS or installer runtime code.

## 8 GB setup, 8 GB PC, 16 GB Pi

The [larger build](full/full.gz) used the final menu code with
TRANSFER_SETUP_BYTES=8000000000 already in the environment, [these
answers](full-answers), and a 3600 second GNU timeout in place of 700.
The base verifier still used the 128 MiB profile. The [fitted PC
selection](full/select-pc99.png) listed the 8 GB setup disk as read-only
and showed the distinct PC target of equal size. QEMU imposes that
read-only property. Physical media could be writable. Both [base](full/base-boot.json)
and [fitted](full/fitted-boot.json) reports had identical target rows,
including zero cancellation writes, [PC](full/verified-pc99.png) and
[Pi](full/verified-pi5b.png) readbacks. Sizes are decimal test values,
not hardware inventory.

On a fresh extraction of the [private archive](full/kit.sha256) all
[checksums](full/received) matched. The following command ran from
that extraction with output in an owned private directory.

    env -i PATH=/nonexistent TMPDIR=/var/tmp ./agentos-media --setup-bytes 8000000000 unpack \
        transfer "$TRANSFER_SHA256" 8000000000 16000000000 setup "$work/installer.raw"

The [receiver](full/fullreceive.gz) matched the [menu pin](full/result.json).
[Full cmp](full/fullcmp.rc) against the fitted QEMU disk, [GPT verification](full/fullgpt.gz)
and [layout inspection](full/fulllayout.gz) passed. The third boot from
extracted media was performed on the small run only. No real device
was written. SSH enrollment and public distribution are excluded.
