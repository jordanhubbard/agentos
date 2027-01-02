# Verify the keyboard installer's GCC inputs offline

[Criteria](criteria.md) · [Base](base) · [Source and binary manifest](result.json) ·
[File digests](SHA256SUMS) · [Link matches](matched.json) · [Versions](versions)

The [keyboard link inventory](../keyboard-link/) identified nine GCC
inputs omitted from the original Ubuntu source review. The new bundle
holds 17 files (221,756,319 bytes). It includes two signed InRelease
files, four indexes, six source files and five amd64 packages.
Keep it separate from the existing 35-file keyboard archives.

| Snapshot pocket | Source version | Link inputs | Copyright file provider |
|---|---|---|---|
| resolute | gcc-15 15.2.0-16ubuntu1 | Seven from libgcc-15-dev and one from libstdc++-15-dev | gcc-15-base |
| resolute-updates | gcc-16 16-20260322-1ubuntu1.1 | libgcc-s1 supplies libgcc_s.so.1 | gcc-16-base |

The writer linker opened libgcc_s.so.1. The writer has no direct ELF
dependency on it. The two base packages supply the actual copyright
files behind the installed documentation links. Verification compares
regular files in separate extracted package trees with the recorded
linker and notice digests. It installs no packages and runs no downloaded
programs. The map includes inputs the linker can discard.

## Repeat

Use the [private Ubuntu source prerequisites](../../jan01/usb-sources/)
plus dpkg-deb and a trusted clean checkout. The fetch needs HTTPS.
Use a private local filesystem, absolute paths and fresh output directories.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    work=$(mktemp -d)
    MGMT_RESULT="$work/fetch" make GUEST_OS=none fetch-installer-gcc
    export INSTALLER_SOURCES="$work/fetch/archives"
    evidence="$PWD/docs/qualification/jan02/keyboard-gcc"
    (cd "$INSTALLER_SOURCES" && sha256sum --strict -c "$evidence/SHA256SUMS")
    MGMT_RESULT="$work/check" make GUEST_OS=none verify-installer-gcc
    cmp "$work/fetch/result.json" "$work/check/result.json"
    for file in result.json matched.json unpacked.json
    do
        cmp "$work/check/$file" "$evidence/$file"
    done
    timeout -k 10 180 make -C "$evidence" test

The [shared collector](../../../../xtask/tests/management/sources.rs)
checks the pinned Ubuntu snapshot signatures, indexes, sizes and digests
for both pockets. The [binary selector](../../../../xtask/tests/management/sources/binary.rs)
requires unique exact source, version, architecture and pool path.
The [offline check](../../../../xtask/tests/management/sources/gcc.rs)
repeats verification from staged copies, unpacks the source packages
and checks [both changelogs](unpacked.json). The individual descriptor
signer keys were absent, so dpkg-source warned for [gcc-15](gcc-15.log)
and [gcc-16](gcc-16.log). Authentication here relies on the Ubuntu
archive signatures and the digests they cover.

No compiler rebuild, binary reproducibility from GCC sources or public
distribution clearance follows. This review covers the recorded GCC
link inputs only. It leaves compiler headers, other package internals
and other installer profiles outside its scope.

## Results

The [initial download](fetch.gz) and [second download](final.gz) were
byte-identical across all 17 entries. The [first replay](offline.gz),
[repeat](verify.gz) and [final path checks](check.gz) matched the
download manifest. All nine inputs and notice hashes matched.
[Negative tests](reject.gz) refused a byte change, an identical file
behind a symlink and one extra file before source extraction.

The [management tests](management.gz) passed 99 with 136 ignored.
The [host suite](host.gz) passed 774 focused tests with 224 ignored.
The original [keyboard bundle](old35.gz) and [GRUB rebuild](old14.gz)
reproduced their previous manifests byte for byte, and the EFI image
matched its pin. Use the original inputs for those last two tests.

    cargo test --locked --offline -p xtask --test management
    taskset -c 0-7 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

Follow the [35-file offline procedure](../../jan01/usb-sources/) and
[14-file GRUB procedure](../pc-grub-inputs/) for the two regressions.
