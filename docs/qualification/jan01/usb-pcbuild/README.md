# Rebuild and boot the PC99 USB payload offline

[Criteria](criteria.txt) · [Input revision](base) · [Build](../../../../boards/installer/pc-rebuild.mk) · [Six output hashes](../../../../boards/installer/pc-rebuild.sha256) · [Hardware gate](https://github.com/jordanhubbard/agentos/issues/468)

Two [exports](export.gz) of the same source revision produced
[identical archives](repeat.gz), including after replacing the local Cargo
lock with its tracked profile copy. The [clean build](clean.gz) used
17,706 checked files, a fresh Cargo home and offline vendored crates.
The [prebuilt SDK](sdk.sha256) supplies seL4. The host compiler, GRUB
modules and packaging tools are external. Offline here describes Cargo
resolution. There was no network namespace isolation.

The [first source-only build](pilot.gz) failed because bundle generation
locates the development seed relative to a Git root. The [retry](retry.gz)
used an empty repository, as does the standalone kit. No checkout history
or operator credentials are needed. The signer warns about the public
development key. Anyone with that seed can sign. Keep the archive private,
use only trusted sources and verify [the outer digest](SHA256SUMS) before
extraction. The inner checks detect accidental changes. They do not
authenticate an archive supplied by an attacker. Retain the [unstripped
ELF](build.txt) in the extraction for symbolization.

The rebuilt 66 MiB GPT matches the [source disk](../../dec28/media-refresh/compare.txt).
The setup menu writes the same ESP into a differently sized disk.
The [read-only USB run](usb-runtime.launch) matched all 64 status bars
and the [entire installed raster](../usb-no-com/second/display.json)
in [5.672 seconds](display.json) with serial and networking disabled.
See [frame](pc.ppm.gz) and [TCG feature warnings](usb-runtime.qemu).
This exercises the survivor diagnostic under QEMU. Physical Ryzen support,
boot from a particular USB controller, production trust, a persistent
runtime and cluster membership remain unqualified.

## Reproduce

Use [these Linux tools](versions), GNU tar, a trusted private temporary
directory and short paths without spaces. Export requires the pinned Git
object, cached dependencies from the [profile lock](../../../../boards/installer/pc-rebuild.lock)
and the four-board SDK 2.3.1-agentos-e60776ac-cr2. A recipient with
the verified archive can start at the digest check. The USB test requires
the repo, cached host test dependencies, jq and MGMT_DEPS pointing to
the unpacked dep tree in [firmware pins](../../dec21/installer/firmware.sha256).

    set -eu
    umask 077
    lab=$(mktemp -d)
    export PC_SOURCE_OUT="$lab/pc"
    timeout 180 make GUEST_OS=none export-pc-sources
    pins=$PWD/docs/qualification/jan01/usb-pcbuild/SHA256SUMS
    (cd "$PC_SOURCE_OUT" && sha256sum --strict -c "$pins")
    mkdir "$lab/work"
    tar xf "$PC_SOURCE_OUT/pc-sources.tar.zst" -C "$lab/work"
    timeout -k 10 600 make -C "$lab/work" -j4
    export PC_REBUILT="$lab/work/build/agentos-pc99.raw"
    MGMT_RESULT="$lab/usb" make GUEST_OS=none test-rebuilt-pc-usb
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

For [source rejection](changed.gz), append x to src/boot/iso/boot/grub/grub.cfg
in a fresh extraction before Make. It failed before creating build.
For [disk rejection](bad.json), overwrite byte zero with x in a scratch
copy and repeat with a fresh result directory. The digest mismatch
stopped the test before QEMU. Both returned Make status 2.
[Management](management.gz) passed 35 with 54 ignored and [host](host.gz)
passed 718 library tests with 195 ignored. The [USB test](usb.gz)
ran separately. Only build and test tooling changed. No new OS gate
or physical operation was performed.
