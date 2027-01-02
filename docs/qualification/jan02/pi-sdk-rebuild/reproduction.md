# Reproduce the Pi SDK comparison

Use a trusted x86-64 Linux host with the [recorded tool versions](versions),
the agentOS locked workspace dependencies cached, rustup proxies on PATH,
GNU Make and tar, sha256sum, jq, DTC, xmllint, libclang, CMake, Ninja,
Clang, LLD, llvm-objcopy and an environment with [seL4 dependencies](python-deps.txt).
The Python interpreter runs the original Microkit and seL4 build system.
Allow several GiB in a private absolute directory with no spaces. Keep
PI_SOURCE_KIT and PI_SDK_SOURCES from [the notice review](../pi-notices/).
Use a clean shell without custom compiler flags or Cargo configuration.

## Prepare dependencies

The network steps use the upstream [Arm GNU toolchain](https://developer.arm.com/-/media/Files/downloads/gnu/15.2.rel1/binrel/arm-gnu-toolchain-15.2.rel1-x86_64-aarch64-none-elf.tar.xz)
and [published checksum](https://developer.arm.com/-/media/Files/downloads/gnu/15.2.rel1/binrel/arm-gnu-toolchain-15.2.rel1-x86_64-aarch64-none-elf.tar.xz.sha256asc).
Keep the Rust 1.94.0 cache separate from agentOS. Fetch the full locked
dependency set, including host dependencies.

    set -eu
    umask 077
    export TMPDIR=/var/tmp
    evidence="$PWD/docs/qualification/jan02/pi-sdk-rebuild"
    pins="$PWD/docs/qualification/jan01/usb-rebuild/sdk-sources.sha256"
    lab=$(mktemp -d)
    export PI_CARGO_HOME="$lab/cargo" PI_RUSTUP_HOME="$lab/rustup"
    arm=arm-gnu-toolchain-15.2.rel1-x86_64-aarch64-none-elf
    (
        cd "$lab"
        curl -fLsS --max-time 600 "https://developer.arm.com/-/media/Files/downloads/gnu/15.2.rel1/binrel/$arm.tar.xz" -o "$arm.tar.xz"
        sha256sum --strict -c "$evidence/arm.sha256"
        tar xf "$arm.tar.xz"
        cp "$PI_SDK_SOURCES"/microkit.tar "$PI_SDK_SOURCES"/sel4.tar "$PI_SDK_SOURCES"/default.xml .
        sha256sum --strict -c "$pins"
        tar xf microkit.tar
        cd microkit
        export CARGO_HOME="$PI_CARGO_HOME" RUSTUP_HOME="$PI_RUSTUP_HOME"
        export RUSTUP_TOOLCHAIN=1.94.0 CARGO_NET_OFFLINE=false
        rustup toolchain install 1.94.0 --profile minimal --target aarch64-unknown-none --no-self-update
        cargo fetch --locked
    )
    export PATH="$lab/$arm/bin:$PATH" CARGO_NET_OFFLINE=true

## Run separately from the agentOS root

    make GUEST_OS=none test-pi-sdk-comparison
    MGMT_RESULT="$lab/compare" taskset -c 0-7 make GUEST_OS=none compare-pi-sdk-rebuild
    cat "$lab/compare/comparison.json"
    MGMT_RESULT="$lab/strict" taskset -c 0-7 make GUEST_OS=none verify-pi-sdk-rebuild

Adjust CPU affinity for the host. The first build target succeeds when
the comparison completes. The strict target also requires all six full
hashes and the final image to match. Check result.json for passed=true.
The recorded strict run returned Make exit 2. Keep work/ private. It
includes sources, board binaries, the rebuilt host tool and control images.
To compare builds with identical absolute paths, move the entire first
result aside before reusing its location. Do not overwrite earlier evidence.

    cargo test --locked --offline -p xtask --test management
    taskset -c 8-15 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
