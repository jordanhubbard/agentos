# Ubuntu source archives for the standard private keyboard kit

[Acceptance](criteria.txt) · [Collector](../../../../xtask/tests/management/sources.rs) · [Exact input mapping](../usb-transfer/components.tsv) · [Media inventory](../usb-board/) · [File and source manifest](sources.json)

The collection covers the nine Ubuntu source versions identified in the
setup review. It contains 29 source files, three signed InRelease files
and three compressed Sources indexes, 362,376,735 bytes in total.
The same Ubuntu package can occur in multiple indexes. Selection uses
the first exact package and version match in the order below.

| Ubuntu snapshot | Packages selected |
|---|---|
| [20270101T070000Z resolute](https://snapshot.ubuntu.com/ubuntu/20270101T070000Z/dists/resolute/InRelease) | busybox, grub2-unsigned |
| [20270101T070000Z resolute-updates](https://snapshot.ubuntu.com/ubuntu/20270101T070000Z/dists/resolute-updates/InRelease) | glibc, grub2, libzstd, openssl, zlib |
| [20261210T120000Z resolute-security](https://snapshot.ubuntu.com/ubuntu/20261210T120000Z/dists/resolute-security/InRelease) | linux, linux-signed |

The January index has kernel 7.0.0-56.56. The December snapshot retains
7.0.0-48.48 as used in the kit. These dates pin a historical build.
This exercise does not assess the suitability of deploying old software.

The reader checks each fixed InRelease size and SHA-256, verifies the
Ubuntu archive signer with gpgv, checks the suite, then authenticates
main/source/Sources.xz and every file in each selected Checksums-Sha256
list, including the .dsc descriptors. See [tool versions and keyring
digest](versions). The operator must trust the checkout and host tools.
The offline verifier repeats that chain from staged private regular files
and requires the exact file set. It ignores any prior result.json.

## Reproduction

Use a trusted, unprivileged Ubuntu build machine with the Ubuntu archive
keyring, Rust dependencies cached, curl, jq, sha256sum, gpgv, xz,
dpkg-dev and package extraction tools. Allow several GiB of private
temporary space for Linux extraction. Use absolute paths on local
storage. The fetch target uses HTTPS and leaves host APT configuration
unchanged. A failed run can leave partial files. Require a passing
result before use and choose a new output directory for each run.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    work=$(mktemp -d)
    MGMT_RESULT="$work/ubuntu" make GUEST_OS=none fetch-installer-sources
    export INSTALLER_SOURCES="$work/ubuntu/archives"

With INSTALLER_SOURCES set to the resulting 35-file directory, these
steps can run offline. Keep the expected hashes separate from that directory.

    evidence="$PWD/docs/qualification/jan01/usb-sources"
    (cd "$INSTALLER_SOURCES" && sha256sum -c "$evidence/SHA256SUMS")
    check=$(mktemp -d)
    MGMT_RESULT="$check/read" make GUEST_OS=none verify-installer-sources
    MGMT_RESULT="$check/extract" make GUEST_OS=none unpack-installer-sources
    cmp "$check/read/result.json" "$evidence/sources.json"
    cmp "$check/extract/result.json" "$evidence/sources.json"
    cmp "$check/extract/unpacked.json" "$evidence/unpacked.json"

## Evidence and limits

The [network run](fetch.gz) completed in 75.19 s. An earlier
[offline attempt](offline1.gz) against an incomplete preliminary download
failed. The [completed preliminary copy](offline.gz) and the Make download
matched byte for byte. After adding the extraction test, the [offline
replay](replay.gz) and [second unpack](confirm.gz) on the Make download
matched the same manifest. Each extracted tree had the expected
[package name and changelog version](unpacked.json). Only one package
tree is retained at a time during this check.

All nine [dpkg-source logs](extract/) report unavailable individual
uploader signature verification. The Ubuntu archive signature and
index digests above are the authentication used here. linux-signed
also emitted a native-version warning. No binary rebuild was attempted.
The evidence does not cover every statically linked dependency,
seL4, the SDK, agentOS sources, build configuration, Pi firmware or
U-Boot. See the [separate board review](../usb-board/). Public
redistribution review remains open. No binary or source assets were
uploaded with this evidence.

A [missing descriptor](missing.gz), [FIFO](fifo.gz) and [same-size
modification](modified.gz) each failed with Make exit 2. Tests used
private copies of busybox_1.37.0-7ubuntu1.dsc and a 20-second outer
deadline. The [management suite](unit.gz) passed 35 tests with 53
ignored. The [host run](finalhost.gz) passed including 718 xtask
library tests with 195 ignored.

    cargo test --offline --locked -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
