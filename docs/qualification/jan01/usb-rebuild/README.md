# Rebuild the Pi diagnostic payload outside the repository

[Criteria](criteria.txt) · [Source list](sources.sha256) · [Output hashes](../../../../boards/rpi5/rebuild.sha256) · [Rebuild recipe](../../../../boards/rpi5/rebuild.mk) · [Hardware gate](https://github.com/jordanhubbard/agentos/issues/468)

The private archive contains the minimal agentOS admission sources and
system description, capability layout, build recipes, U-Boot v2024.07
source, prebuilt Microkit SDK 2.3.1 and firmware inputs. Keep it private.
It is separate from the credential-free [installer](../usb-transfer/).
It includes neither the SSH environment nor a deployable cluster.

The [standalone build](fresh.gz) regenerated the 96 MiB source disk,
95 MiB FAT, all seven files and Arm virt firmware reader byte for byte.
The 16 GB installer output uses the same FAT in a larger disk. Use the
[installer inventory](../usb-board/) for the actual installed file hashes.
The 96 MiB intermediate is **not** an installation target. No device
operation is part of this procedure.

## Reproduce

Use the [recorded toolchain](versions) with GNU Make and tar, host
development headers, Clang and LLD, AArch64 cross GCC and binutils,
Bison, Flex, M4, dtc, mtools, sfdisk and fsck.fat. Set ARM_INPUTS to
the absolute private [input directory](../../../../boards/rpi5/inputs.sha256)
used by the board review. Work only in trusted private directories on
Linux with short paths without spaces.

    set -eu
    umask 077
    export TMPDIR=/var/tmp
    work=$(mktemp -d)
    PI_SOURCE_OUT="$work/kit" make GUEST_OS=none export-pi-sources
    expected="$PWD/docs/qualification/jan01/usb-rebuild/kit.sha256"
    (cd "$work/kit" && sha256sum --strict -c "$expected")

On a second Linux host copy only pi-sources.tar and obtain the trusted
[archive digest](kit.sha256) separately. Verify it before extraction.
With kit and expected set to the absolute directory and digest file,
the following needs neither a Git checkout nor a network download.

    (cd "$kit" && sha256sum --strict -c "$expected")
    fresh=$(mktemp -d)
    tar xf "$kit/pi-sources.tar" -C "$fresh"
    (cd "$fresh" && unset ARM_INPUTS MICROKIT_SDK SEL4_SDK && make)
    cat "$fresh/build/result.json"

Always unpack into a new directory. The Makefile creates build once,
checks the source and input hashes and compares both generated CNode
sections to admission.caps. Preserve errors and logs before retrying.
The tested second build used a new directory on the same host. The
[initial Bison attempt](pilot.gz) lacked a working path to M4.
The [next attempt](retry.gz) lacked the cross-linker's libbfd.
For locally unpacked tools here, aux and cross are the package roots.
The [successful checkout run](third.gz) and exported build used

    export PATH="$cross/usr/bin:$aux/usr/sbin:$aux/usr/bin:$PATH"
    export M4="$aux/usr/bin/m4" BISON_PKGDATADIR="$aux/usr/share/bison"
    export LD_LIBRARY_PATH="$cross/usr/lib/x86_64-linux-gnu"

Two independent exports compared equal ([one](export.gz), [two](repeat.gz)).
The exporter [refused an existing destination](existing.gz) without
changing the archive. Appending a comment to [admission.c](source.gz)
and changing [fixup4.dat](input.gz) in separate test states each failed
before creation of the build directory.

## Kernel and source boundaries

The [upstream release](https://github.com/seL4/microkit/releases/tag/2.3.1)
Linux x86-64 SDK asset digest matches the pinned archive. The Pi build
selects rpi5b_2gb/debug. Its [configuration](selected-config.txt) enables
AArch64 BCM2712, MCS and hypervisor support with one node and 16 domains.
The [SDK objects](pi-sdk.sha256) include a prebuilt kernel, initialiser,
monitor, loader and runtime library. Reproducing the composite image
does not independently reproduce those objects or prove this configuration.

The separate private [source archive hashes](sdk-sources.sha256) cover
the [release-day manifest](https://github.com/seL4/microkit-manifest/blob/62206754f47f485aa5ad1604808463bb26fd53d9/default.xml)
and local Git archives for its exact Microkit 2.3.1 and seL4 16.0.0
commits. These are source candidates for the SDK. Matching the manifest
alone cannot prove those sources generated the published binaries.
The repository kernel submodule tip differs. To reproduce the two
source archives in a fresh directory from the checkout use

    src=$(mktemp -d)
    git -C vendor/microkit archive --format=tar --prefix=microkit/ -o "$src/microkit.tar" ec86afdcd662b5976d11d4994acf1b11a2979882
    git -C vendor/sel4 archive --format=tar --prefix=sel4/ -o "$src/sel4.tar" 6e7c3b733d296cfd88d5fbf635c96e447a882374

## Regressions and execution

    make GUEST_OS=none qualification-pi-sdk
    make GUEST_OS=none qualification-arm-admission
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The [SDK conflict check](sdk.gz) passed including expected empty-SDK
refusals. [Host tests](host.gz) passed including 718 xtask library
tests with 195 ignored. The [Arm qualification](admission/result.json)
ran for 89.699 s. Its Pi disk and virt reader matched the standalone
build by cmp. See the [digests](admission/SHA256SUMS) and [events](admission/events.jsonl.gz).
The [Arm virt target](admission/node.serial.gz) exercised the two workers,
private IPC pressure, eviction and cross-write retirement. The emulated
[Pi 4](admission/sd-board.serial.gz) read 2,825,196 bytes, accepted the
payload digest and refused the board. Changed, extended and missing
images produced hash, length and FAT load refusals respectively. No Pi 5
execution, physical installation, production OS change or redistribution
clearance follows.
