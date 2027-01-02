# Rebuild the keyboard setup programs and verify the received disks

[Acceptance](criteria.txt) · [Operator steps](START.md) ·
[Media](../writer-source/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The [first export](baseline.gz) at 36f6b9047 succeeded while the
[standalone rebuild](stale.gz) rejected the updated writer and readback
binaries. Both checksum entries still described earlier executables.
The [new pins](../../../../boards/installer/local-rebuild.sha256)
match the independently tested [programs](../writer-source/inputs).
The keyboard installer hash is unchanged. The exporter now builds and
checks the extracted sources in private scratch before moving the archive
into place. Replaying these pins requires a compatible build environment.

The [inventory reader](../../../../xtask/tests/management/inventory.rs)
requires the specific compact keyboard transfer. Its independently
supplied digest must match the [recorded manifest](../writer-source/media.json).
After checking each packed and raw digest it walks the FAT, embedded
GRUB archives and initrd, including the hardlink between init and the
installer. It checks both setup executables against the source rebuild
pins and excludes the host readback path. It compares both embedded
board archives with the standalone transfer files. The resulting
[642 paths](inventory.json) include the PC seL4 kernel and Pi boot
assets. Only the four verified transfer files from private staging
are copied into the kit. No file from a received disk is executed.

## Repeat on the build host

Use the [writer toolchain](../writer-source/versions), Make, static
glibc, OpenSSL and libzstd development files, mtools, GNU tar, jq,
Rust and cached Cargo dependencies. Set TRANSFER_DIR to the private
compact transfer from the previous keyboard run. Use trusted local
storage and the madmax checkout for identical build paths.

    set -eu
    umask 077
    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    export TRANSFER_DIR
    export TRANSFER_SHA256=5d2f2b445c3f16d5990556411209c83b7216556baedb66b706672643f26ca7fc
    work=$(mktemp -d)
    MGMT_RESULT="$work/check" make GUEST_OS=none inventory-writer-transfer
    for name in kit repeat; do
        PRIVATE_OUT="$work/$name" make GUEST_OS=none export-writer-rehearsal
    done
    cmp "$work/kit/private.tar" "$work/repeat/private.tar"
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test management

On this host [first](kit.gz) and [second](repeat.gz) exports produced
the same [archive digest](kit.sha256). Compare the received file
against a trusted copy of that pin before extracting. The included
[manifest](SHA256SUMS) also depends on the Rust executable build.
The archive is private, unsigned, contains no SSH enrollment and is
limited to the QEMU-tested diagnostic profile. It does not qualify
physical hardware or establish redistribution rights. The old
[full-size fitted replay](../media-readback/) is specific to ad50ff93c.
Keep that historical source, archive and evidence together.

## Validation

The [operator commands](operator.gz) ran from a fresh extraction with
an empty environment except PATH=/usr/bin:/bin and HOME set to the
extraction directory. All three C programs rebuilt and matched. The
setup and both target disks unpacked and matched [raw pins](disks.sha256).
This is a second build on the same Linux host. The earlier standard
capacity [terminal inventory](prior.gz) also passed and produced the
same JSON as its [original](../writer-display/inventory.json).

| Fault or regression | Observed result |
|---|---|
| [Compiler failure](failbuild.gz) using CC=false | No setup-programs.tar published |
| [Changed writer](changed.gz) in an extracted source archive | Only the writer checksum failed |
| [Wrong transfer pin](badhash.gz) | Inventory refused before export |
| [Replaced byte 201](corrupt.gz) in a copy of the packed setup disk | Setup hash mismatch, no private.tar published |
| [Management](management.gz) | 45 passed and 69 ignored, including a passing check for mismatched writer pins, missing installer and unexpected host verifier |
| [Host](host.gz) | 745 focused tests passed and 212 ignored |

The [fresh KVM boot](boot.gz) consumed the transfer extracted from
private.tar. Both PC99 and Pi 5B selections cancelled with zero bytes
written before each successful installation. The [result](boot.json)
matches the [original](../writer-source/keyboard.json) byte for byte.
This boots the x86-64 installer and verifies target contents. The Pi
payload does not execute in this test.

    export TRANSFER_DIR="$operator/transfer"
    export PC99_BYTES=136315392 PI5B_BYTES=251659776
    unset TRANSFER_SETUP_BYTES BOOT_DISKS BOOT_RECEIPT INSTALLER_OUT
    unset PC99_SHA256 PI5B_SHA256 INSTALLER_SHA256
    MGMT_RESULT="$work/boot" make GUEST_OS=none test-installer-transfer
