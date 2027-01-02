# Fitted keyboard rehearsal inventory

[Operator guide](START.md) · [Manifest](media.json) · [Independent program pins](../../../../boards/installer/local-rebuild.sha256) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

This private diagnostic profile covers one reviewed set of files. It has
an 8,000,000,000-byte x86-64 UEFI keyboard setup disk, a PC99 diagnostic
disk of the same length and a 16,000,000,000-byte Pi 5B diagnostic disk.
There is no SSH enrollment. The [compact profile](../writer-rebuild/)
and all historical manifest checks remain separate.

## Evidence

The source was the option 3 menu rehearsal at c884ce2ac54446a9d7bad765adc4ebd8a7bebd08.
The fitted setup hash comes from its [earlier test](tested.json), also
covering the written PC and Pi disks. The base setup EFI and initrd
hashes came from that run's independently extracted FAT and GRUB files.
The remaining component hashes come from the existing writer-rebuild
list. The installer and writer C sources match the menu revision.
[Source replay](source.gz) reproduced all three local-rebuild pins.

[Inventory](inventory.json.gz) binds the exact manifest to independent
lengths, streams all three disks, checks FAT, GRUB, the initrd including
the installer hard link, matching nested target bytes and metadata,
and requires the readback tool to remain off setup. Only verified
scratch copies enter the archive. The exporter runs the packaged
receiver again and rebuilds the programs from setup-programs.tar.
It includes the keyboard receipt and corresponding raw disk checksums.
See the [archive contents](kit.sha256). The receiver uses the same
decoder as the inventory, so these runs do not constitute independent
implementations of stream validation.

The [original inventory](standard.gz) rejected the fitted profile.
The fitted reader refused [missing Pi](reject-missing.gz), [extra file](reject-extra.gz),
[swapped setup and PC](reject-swapped.gz), [changed packed byte](reject-changed.gz),
[base manifest](reject-base.gz) and [SSH enrollment edit](reject-enrolled.gz).
No case exported a transfer. The last two fail at the pinned manifest
digest. The [role tests](roles.gz) also challenge the enrollment flag
directly. The directory check applies to a trusted private input and
cannot prevent a concurrent owner changing the directory.

We [unpacked all three images](guide.gz) from the first export and
checked their individual hashes. The [receipt-bearing export](bound.gz)
had the same receiver, source archive, guide, disk hashes and four transfer
files by byte comparison. Its private.tar SHA-256 was
`dc33c265701802d73c41c5628aa6040886eeaa2d08f7de547635caabebda8918`.
A new [keyboard run](boot.gz) from this transfer took 227.58 s.
[The new receipt](from-archive.json) matches tested.json byte for byte.
Both cancellations wrote zero bytes. Both confirmed writes had matching
full readback hashes. All writes were to scratch disks. No PC or Pi
target boot, physical device operation or distribution clearance follows.

## Reproduce

Use the [fitted keyboard dependencies](../fitted-transfer/) on a Linux
KVM host. Use the exact retained transfer for this manifest. A new menu
run can legitimately generate different GPT identifiers and requires
its own review. Do not copy new hashes over these checks.

    set -eu
    umask 077
    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    work=$(mktemp -d)
    export TRANSFER_DIR=/absolute/path/to/verified/transfer
    export TRANSFER_SHA256=dbe81f0edd491fb9cb94c76a07c59dc88d00b097a1f295ef370b207049eb4515
    export PRIVATE_OUT="$work/archive"
    make GUEST_OS=none export-fitted-rehearsal
    mkdir "$work/check"
    tar -xf "$PRIVATE_OUT/private.tar" -C "$work/check"
    (cd "$work/check" && sha256sum --strict -c SHA256SUMS)
    export TRANSFER_DIR="$work/check/transfer" TRANSFER_SETUP_BYTES=8000000000
    export PC99_BYTES=8000000000 PI5B_BYTES=16000000000 MGMT_RESULT="$work/boot"
    taskset -c 8,10,12,14 make GUEST_OS=none test-installer-transfer
    cmp "$MGMT_RESULT/result.json" "$work/check/tested.json"

These commands extract the freshly built archive locally. For a received
archive, check its independently supplied SHA-256 first as in START.md.
The private transfer and disk images are excluded from Git.

## Second checkout

Two [exports](issue.gz) and [repeat](repeat.gz) in a separate checkout
based on d402afee3 were byte-identical under cmp. Their private.tar
SHA-256 was `d88f8aa0f5d9a09fd6daa782181f7c0611aaa9f2f5bb491dc2cc5a946d2d69a2`.
The [second contents](second.sha256) differed from the first kit only in
the receiver and its checksum record. All 20 [differing bytes](receiver.diff)
were inside the GNU build ID. Retain separate hashes for distribution.
The [operator steps](second-guide.gz) rebuilt the source and verified
the full 32 GB of raw output again. The keyboard rerun above used the
first transfer. All four transfer members compare equal in both checkouts.

The [compact control](compact2.gz) still passed. The [management suite](management.gz)
passed 59 with 85 ignored. The [host and media tests](host.gz)
passed including 754 focused library tests with 214 ignored and both
CLI tests. Run with the repository toolchain and a fresh private build directory.

    cargo test --locked --offline -p xtask --test management
    make -j4 GUEST_OS=none test-host test-media-unpack BUILD_TMP_DIR="$(mktemp -d)"
