# Build keyboard setup from two standalone payloads

[Criteria](criteria.txt) · [Source archive digests](sources.sha256) ·
[Input digests](inputs) · [Build host](versions) · [Physical gate](https://github.com/jordanhubbard/agentos/issues/468)

The Linux host menu now accepts the verified outputs of the private
[PC build](../usb-pcbuild/) and [Pi build](../usb-rebuild/) together.
No earlier pair run, QEMU guest snapshot or private signing credential
is needed to pass their images to the menu. The builds still rely on
pinned prebuilt SDK components and the PC development key is public.
Use trusted private scratch directories and protect the entire path.
The copies use regular files, no final symlink, exact sizes, bounded
reads and repository digest pins. This assumes trusted parent directories
and local storage. A byte limit does not bound filesystem stalls.

## Reproduce on Linux

Verify the two archives against [sources.sha256](sources.sha256)
before extraction. Run each standalone build using its instructions.
Set pc and pi to the respective absolute extraction roots. Keep the
Pi build tree together. The QEMU reader lives alongside the disk under
virtboot and stays off the installed media. Use the [local setup
prerequisites](../usb-local/) including KVM, firmware, HID and USB
modules, MGMT_DEPS and USB_MODULE. Allow space for two full target
images plus temporary disk copies. Use a trusted local filesystem.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
unset PAIR_INPUT PC99_BYTES PI5B_BYTES MGMT_PUB
export PC_REBUILT="$pc/build/agentos-pc99.raw"
export PI_REBUILT="$pi/build/pi.raw"
make GUEST_OS=none test-rebuilt-menu
make GUEST_OS=none install-media
```

For this run select 1 and enter 8000000000 and 16000000000 followed
by BUILD. These capacities are for two QEMU target files. The
[original interface](original.json) still takes PAIR_INPUT by itself.
That regression used the same three files in the old directory layout
and capacities 69206016 and 100663296. Never use those intermediate
sizes as a physical installation recipe.

Set provision to the absolute evidence directory printed after BUILD.

```sh
export BOOT_RECEIPT="$provision/result.json" BOOT_DISKS="$provision/boot-disks"
jq -e '.passed and .evidence.pc99.bytes == 8000000000 and .evidence.pi5b.bytes == 16000000000' "$BOOT_RECEIPT"
export PC99_SHA256=$(jq -er .evidence.pc99.sha256 "$BOOT_RECEIPT")
export PI5B_SHA256=$(jq -er .evidence.pi5b.sha256 "$BOOT_RECEIPT")
work=$(mktemp -d)
export INSTALLER_OUT="$work/setup" MGMT_RESULT="$work/keyboard"
make GUEST_OS=none installer-usb-local
(cd "$INSTALLER_OUT" && sha256sum --strict -c SHA256SUMS)
export INSTALLER_SHA256=$(cut -d' ' -f1 "$INSTALLER_OUT/SHA256SUMS")
make GUEST_OS=none test-installer-local
make GUEST_OS=none installer-transfer
```

## Evidence

At [base](base) the [old interface](before.gz) required a prior pair.
The [first implementation](disks.gz) omitted the firmware reader and
[failed](missing.json) after the PC build. The revised path checks
all three private copies before provisioning. The [negative tests](negative.gz)
reject partial or mixed selection, relative paths, directory, symlink,
FIFO, incorrect PC or Pi bytes, missing reader and altered reader.
The command exits before guardian launch and its private staging is removed.

The [provisioning result](provision.json) covers the two target sizes,
GPT and MBR layout, filesystem and compressed round trips.
[Boot events](events.jsonl) include PC QEMU display and USB exercise.
The [Arm virt firmware](pi-reader.log.gz) checked the Pi payload digest
without executing that board payload. The [host run](host.gz) passed
727 library tests with 203 ignored. The separate [management run](management.gz)
passed 38 with 55 ignored. Reproduce with `make GUEST_OS=none -j4 test-host`
and `cargo test --locked --offline -p xtask --test management`.

## Keyboard and source checks

A [wrong-size run](keyboard.gz) inherited the compact capacities
136315392 and 251659776 from a previous lab. The [console](mismatch/confirm-pc99.png)
showed no matching target. The test reached its PC deadline with
[zero bytes written](mismatch/result.json). Keep that failure.
The Make preflight now compares both independently requested sizes and
hashes against the two info files in the checked initrd before launching
QEMU. [Wrong PC size](badpc.gz), [wrong Pi size](badpi.gz) and
[wrong Pi hash](badhash.gz) all exited 2 with no QEMU result directory.
To reproduce use the setup exports above and a fresh MGMT_RESULT for
each command. Run after the build and before any physical operation.

    PC99_BYTES=136315392 PI5B_BYTES=251659776 make GUEST_OS=none test-installer-local
    PC99_BYTES=8000000000 PI5B_BYTES=251659776 make GUEST_OS=none test-installer-local
    PI5B_SHA256="$PC99_SHA256" make GUEST_OS=none test-installer-local

Current exports also include a [host readback tool](../media-readback/).
The commands below use its updated archive pin. The original archive
identity in sources.sha256 applies to the earlier two-program build.

The keyboard PID 1 and disk writer are C programs. The Rust build menu
runs on the Linux host. [Two exports](programs.gz) of the application
sources were [identical](programs2.gz). The [isolated build](replay.gz)
reproduced both installed programs byte for byte. Appending
`int changed_for_test=1;` to writer.c before building a fresh extraction
[failed the writer check](changed.gz). Use GNU tar, static glibc,
OpenSSL and libzstd development libraries and the [tested tools](versions).

    work=$(mktemp -d)
    LOCAL_SOURCE_OUT="$work/apps" make GUEST_OS=none export-local-installer-programs
    pins=$PWD/docs/qualification/jan01/media-readback/programs.sha256
    (cd "$work/apps" && grep '  setup-programs.tar$' "$pins" | sha256sum --strict -c -)
    mkdir "$work/replay"
    tar xf "$work/apps/setup-programs.tar" -C "$work/replay"
    make -C "$work/replay"

The [offline Ubuntu check](ubuntu.gz) reproduced the [nine package
source manifest](../usb-sources/sources.json). The separately checked
[SDK source candidates](../usb-rebuild/sdk-sources.sha256) do not
establish which sources built vendor binaries. These are private
engineering artifacts. Public redistribution review, native hardware
validation, persistent management SSH on the targets and cluster
installation remain open. No physical disk write is authorized.

## Private diagnostic kit

The [standard capacity run](standard.gz) finished in 201.95 s under
QEMU x86-64 KVM with OVMF, a virtual USB keyboard, read-only setup
drive, two blank virtual USB disks and no NIC or serial console.
[Inventory](inventory.png) · [PC confirmation](confirm-pc99.png) ·
[PC verified](verified-pc99.png) · [Pi confirmation](confirm-pi5b.png) ·
[Pi verified](verified-pi5b.png). [Both cancellations](result.json) wrote
zero bytes. The test compared whole-disk digests after poweroff and
rechecked the setup image. Sparse writes to blank virtual media do
not measure physical flash durability or performance.

[Transfer receipt](transfer.json) · [Manifest](media.json) ·
[Component pins](embedded.sha256) · [Full inventory](inventory.json)

For the exact archived kit, export TRANSFER_DIR pointing at the private
four-file media directory. This verification uses the independent pin
below. A fresh build can change GPT identities and archive bytes. Use
the new trusted transfer result to verify a rebuild and review the
new contents separately. The inventory targets each require their own
compiled manifest and component pins.

    unset PC99_BYTES PI5B_BYTES
    export TRANSFER_SHA256=f7aea68bff094d730add9871e2f1d3ecbd4837e319b36357964e689cba5c45e8
    work=$(mktemp -d)
    make GUEST_OS=none verify-installer-transfer
    TRANSFER_RAW="$work/installer.raw" make GUEST_OS=none unpack-installer-transfer
    MGMT_RESULT="$work/report" make GUEST_OS=none inventory-rebuilt-transfer
    cmp "$work/report/result.json" docs/qualification/jan01/rebuilt-menu/inventory.json

The [copied kit](verify.gz) passed. The [unpacked regular file](unpack.gz)
matched the original 128 MiB setup disk byte for byte. The [new](inventory.gz)
and [prior](oldinventory.gz) readers found the same 642 names with
[seven changed entries](changed-files). Those include the setup EFI and
initrd, the installer under two names, the writer and the PC archive
and its metadata. All extracted PC and Pi target files matched. The old
inventory reproduced its original report exactly. Each reader rejected
the opposite kit ([new](wrongnew.gz), [old](wrongold.gz)). The final
[host](hostfinal.gz) and [management](mgmtfinal.gz) suites passed with
727 and 38 tests respectively, 203 and 56 ignored. The inventory and
keyboard scenarios above ran separately. No target code was changed.
