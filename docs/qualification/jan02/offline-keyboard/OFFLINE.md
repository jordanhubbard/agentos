# Offline keyboard client for private QEMU diagnostics

Use an unprivileged Linux x86-64 account in a trusted directory without
spaces or commas. Allow 1 GiB free. No credentials, physical device access
or SSH enrollment are needed. This kit contains a prebuilt decoder and
three compressed images. Only the hosted preparation client is rebuilt.
The embedded installer and the images use synthetic device sizes.
Never attach host disks. Do not redistribute this private kit.

The builder needs a clean committed agentos-prep checkout, a populated Cargo
cache and the matching keyboard-console.tar from the source build. Run

    umask 077
    export KEYBOARD_ARCHIVE=/absolute/path/to/keyboard-console.tar
    export PACKAGE="$(mktemp -d)/package"
    make offline-package

Authenticate the resulting keyboard-offline.tar.gz SHA-256 separately
before unpacking anywhere. The receiver needs GNU Make, Bash, Git, Rust,
Cargo, g++, jq, GNU coreutils, tar, gzip, procfs and Linux libraries for
the decoder. Use a new private directory on each attempt.

    set -eu
    umask 077
    work=$(mktemp -d)
    cd "$work"
    printf '%s  %s\n' "$EXPECTED_SHA256" "$ARCHIVE" | sha256sum --strict -c -
    tar xf "$ARCHIVE"
    make offline-check

The check uses an empty Cargo home, bundled dependencies and offline
Cargo. It verifies all three images, extracts them as private files in
extracted/ and checks full SHA-256 digests. Use the client interactively
from a new output directory with the authenticated manifest pin.

    mkdir manual
    cd manual
    ../target/native/release/agentos-prep "$work/client" "$(cat ../manifest.sha256)"

For an isolated VM trial use the QEMU section of boot/START.md from the
kit root with extracted/setup.raw copied to setup.raw. Avoid passing
the reference images as blank drives. Pi payload execution remains untested.
