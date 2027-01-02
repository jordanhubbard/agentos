# Pi 5B keyboard installer notice review

[Criteria](criteria.txt) · [Review record](result.json) · [39 file pins](../../../../boards/rpi5/notices.sha256) · [Hardware issue](https://github.com/jordanhubbard/agentos/issues/468)

For the standard keyboard kit, the [reader](../../../../xtask/tests/management/pi_notices.rs)
matches the seven Pi FAT file hashes in the [previous installer inventory](../../jan01/usb-board/)
against [the rebuild manifest](../../../../boards/rpi5/rebuild.sha256).
It also checks the config and four firmware files directly. The two
generated files u-boot.bin and agentos.img are compared by recorded
digests here. See [the standalone rebuild](../../jan01/usb-rebuild/)
for their generation. This run neither mounted a disk nor booted a Pi.

## Collect privately

Use Linux, GNU Make, GNU tar (tested with 1.35), Git (2.53.0), curl,
sha256sum, jq and the locked workspace with cached Cargo dependencies.
Run as an ordinary user with trusted local parents. Use the original
[ARM_INPUTS](../../../../boards/rpi5/inputs.sha256) directory for
the first step. Skip it if you already have the [exact kit](../../jan01/usb-rebuild/kit.sha256).
Only fetch-pi-sdk-sources needs network access. It creates disposable
bare repositories under a new directory. Do not reuse partial outputs.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    work=$(mktemp -d)
    export PI_SOURCE_OUT="$work/kit" PI_SDK_SOURCES="$work/sdk"
    make GUEST_OS=none export-pi-sources
    export PI_SOURCE_KIT="$PI_SOURCE_OUT/pi-sources.tar"
    make GUEST_OS=none fetch-pi-sdk-sources
    export MGMT_RESULT="$work/review"
    make GUEST_OS=none export-pi-notices
    cmp "$MGMT_RESULT/result.json" docs/qualification/jan02/pi-notices/result.json
    cmp "$MGMT_RESULT/notices/SHA256SUMS" boards/rpi5/notices.sha256
    (cd "$MGMT_RESULT/notices" && sha256sum --strict -c SHA256SUMS)

Keep the review directory private and separate from the operator media.
The review requires the [manifest](https://github.com/seL4/microkit-manifest/blob/62206754f47f485aa5ad1604808463bb26fd53d9/default.xml)
and [exact Git archive hashes](../../jan01/usb-rebuild/sdk-sources.sha256).
The [Microkit](https://github.com/seL4/microkit/tree/ec86afdcd662b5976d11d4994acf1b11a2979882)
and [seL4](https://github.com/seL4/seL4/tree/6e7c3b733d296cfd88d5fbf635c96e447a882374)
commits are source candidates. The latter differs from vendor/sel4
at e60776ac in this checkout. Six [SDK pins](../../jan01/usb-rebuild/pi-sdk.sha256)
cover the debug kernel, initialiser, loader, monitor, config and runtime
library. No binary rebuild of the published SDK is established.

The 39 files include agentOS LICENSE, LICENCE.broadcom, default.xml,
15 U-Boot Licenses files, five SDK notices, five Microkit source notices
and eleven seL4 source notices. The SDK and Microkit notice trees matched.
This collects top-level notices. It does not classify individual linked
files, determine terms for the DTB or firmware, cover other installer
profiles or clear public redistribution.

## Validation

The [fetch](fetch.gz) reproduced all three inputs. The older local
directory also had a separate SHA256SUMS file excluded from this
comparison. An [existing directory](existing.gz) was refused unchanged.
[Two](final.gz) [exports](repeat.gz) and a [third](fresh.gz) using the
[freshly packaged kit](kit.gz) matched byte for byte. All 39 files
also matched an independent extraction from the original inputs.
[Changed kit](changed.gz), [linked archive](linked.gz),
[missing manifest](missing.gz) and [substituted source](substitute.gz)
each produced Make exit 2, passed=false and no notices directory.

[Management](unit.gz) passed 90 tests with 117 ignored.
[Host](host.gz) passed including 771 library tests with 221 ignored.

    cargo test --locked --offline -p xtask --test management
    taskset -c 0-7 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
