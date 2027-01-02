# Inventory the private PC99 and Pi 5B keyboard kit

[Criteria](criteria.txt) · [Inventory](inventory.json) · [Reader](../../../../xtask/tests/management/inventory.rs) · [Media handling](../../../../tools/media-writer/) · [Hardware issue](https://github.com/jordanhubbard/agentos/issues/468)

Use only the original [standard keyboard transfer](../usb-transfer/).
The reader requires its exact manifest digest in the checkout and from
the caller. It reuses the regular-file staging checks and verifies the
packed streams, Zstandard framing and raw digests before invoking mtools
or GNU tar. It reads FAT data in private scratch without mounting or
writing a device. It never runs the contents. A renamed, fitted or SSH
kit needs separate review. This test makes no hardware claim.

    export TRANSFER_DIR=/absolute/path/to/media
    export TRANSFER_SHA256=86c07a127519d55d47521f0d696360f92694e785f985af088ca1b8cb4d69a1b9
    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    export MGMT_RESULT="$(mktemp -d)/inventory"
    make GUEST_OS=none inventory-installer-transfer
    evidence="$PWD/docs/qualification/jan01/usb-board"
    cmp "$MGMT_RESULT/result.json" "$evidence/inventory.json"

Requires [these tools](versions), cached Cargo dependencies, mcopy,
jq and sha256sum. Observed final test time was 18.42 seconds. Sizes
and SHA-256 digests cover **642 regular file paths** across the
nested layers. The same bytes can occur in multiple layers.

| Layer | Paths | Cross-check |
|---|---:|---|
| Setup and PC EFI system partitions | 2 | [Setup EFI](../usb-transfer/embedded.sha256) and [PC EFI](../../dec28/media-refresh/compare.txt) |
| Setup GRUB archive | 305 | 302 support files, configuration, Linux and initrd |
| PC GRUB archive | 305 | Same support files, configuration, seL4 and root task |
| Setup initrd | 23 | Installer and writer, runtime components and both board archives with exact digest and capacity metadata |
| Pi FAT | 7 | [Four firmware files including LICENCE.broadcom](../../../../boards/rpi5/inputs.sha256), [configuration](../../../../boards/rpi5/config.txt), loader and payload |

The PC kernel matches board/x86_64_generic/release/elf/sel4_32.elf
in the [SDK record](../../sdk.sha256). The [PC media recipe](../../../../xtask/src/qualification/media.rs)
also supplies the root module. The Pi loader and payload match the
[admission profile](../../../../xtask/src/qualification/provision.rs).
The embedded U-Boot command contains the observed image length and
digest check. [Pi media](../../../../boards/rpi5/media.mk) uses the
2.3.1 SDK, rpi5b_2gb debug configuration, U-Boot v2024.07 and pinned
Raspberry Pi firmware. None of these comparisons establishes execution,
kernel proof coverage or independent provenance of every compilation.

The static GRUB archive offsets are 621168 and 140192 bytes within
the respective EFI files. GNU tar lists and streams regular members
until the archive terminator. A lone zero block warning is expected
for these standalone builds. The reader checks counts, boundaries and
known component hashes. It assumes this exact packaging and simple
member names. It does not enumerate unused disk sectors, non-file
metadata or code statically linked into the enclosing executables.

## Review material

The [package versions](../usb-transfer/components.tsv) matched the
installed binary versions. The [nine package notice hashes](notices.sha256)
and [302 GRUB hashes](grub.sha256) were checked on the packaging host.
For independent comparison on a matching Ubuntu system run

    sha256sum -c "$evidence/notices.sha256"
    (cd /usr/lib/grub/x86_64-efi && sha256sum -c "$evidence/grub.sha256")
    for stage in setup pc99; do
        jq -r --arg k "$stage/grub/boot/grub/x86_64-efi/" '.files|to_entries[]|select(.key|startswith($k))|.value.sha256+"  "+(.key|ltrimstr($k))' "$evidence/inventory.json" | cmp - "$evidence/grub.sha256" || exit 1
    done

The private [review bundle manifest](review.sha256) covers copies
of those notices, matching [Pi build inputs](inputs.log), package table,
media manifest and inventory. Validate inside the separate bundle using
sha256sum -c with the repository copy of review.sha256. Keep it outside
the four-file operator directory. This collection has no operator keys.

This remains a private diagnostic build. Public release work still
includes mapping the exact kernel, root task, first-party builds,
Linux, GRUB, BusyBox, libraries and drivers to complete source and
build inputs, reviewing vendor terms and assembling applicable notices.
The SDK binary archive and host package notices alone cannot establish
that work is complete. No public release assets changed.

## Regression history

The [first run](first.gz) failed on tar seeks from a nonzero offset.
Staging the embedded stream from offset zero fixed it. The [second](second.gz)
identified the var/run symlink. The [third](third.gz) treated the empty
hard-link entry for bin/agentos-install as its content. The newc reader
checks the link to /run and matches device and inode to the data in init.
The [fourth](fourth.gz) and [final](final.gz) runs produced identical
inventory bytes. A [wrong manifest](wrong.gz) failed before parsing.
Tests cover altered member contents, digest and size, broken link
identity and every truncation of a small newc fixture.

    cargo test -p xtask --locked --offline --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

[Management](unit.gz) passed 34 tests with 50 ignored. The [host suite](host.gz)
passed including 718 xtask library tests with 195 ignored.
