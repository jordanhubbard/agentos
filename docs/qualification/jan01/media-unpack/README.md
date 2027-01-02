# Extract keyboard media without the source tree

[Operator instructions](OPERATOR.md) · [Criteria](criteria.txt) · [Base](base) · [Scope](https://github.com/jordanhubbard/agentos/issues/468)

Build on x86-64 Linux. The previous workflow required a checkout and
a Cargo integration test to publish the setup file. The new binary
uses the same verifier as the management harness. It streams SHA-256
in process and can also publish either board independently. Its [dynamic
dependencies](ldd) were the system loader, glibc and libgcc. No support
for arbitrary libc versions, other operator architectures or operating
systems has been established.

Use trusted private local storage including the scratch and output
parents. A fresh transfer has exactly four regular files. Staging checks
each open file and limits reads to its observed length plus one. The
trusted manifest pin binds all three archive and raw digests. Verify
the expected capacities independently. Check one Zstandard frame per
file, declared and decoded lengths, and an 8 MiB maximum window.
The selected image remains a temporary file in the destination directory
until every stream passes and a fresh read verifies the synced file.
Exclusive publication and directory sync follow. This assumes trusted
parents and same-account processes. Filesystem stalls, power loss and
subsequent tampering remain outside this check.

## Reproduction

Use the [original transfer prerequisites](../usb-transfer/). For the
small test, set TRANSFER_DIR to the transfer matching the [saved
manifest](small.json) and TRANSFER_SHA256 to the independently retained
[issuer pin](../usb-transfer/package-small.json). Run on a Linux KVM
host with OVMF and QEMU for the keyboard test. No physical disks enter
these commands.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    make GUEST_OS=none media-unpack test-media-unpack
    work=$(mktemp -d)
    cp _build/tools/agentos-media "$work/"
    export PC99_BYTES=136315392 PI5B_BYTES=251659776
    export INSTALLER_OUT="$work" MGMT_RESULT="$work/boot"
    for target in setup pc99 pi5b; do
        name=$target
        if test "$target" = setup; then name=installer; fi
        (cd "$work" && env -i PATH=/nonexistent ./agentos-media unpack \
            "$TRANSFER_DIR" "$TRANSFER_SHA256" 136315392 251659776 \
            "$target" "$work/$name.raw") > "$work/$target.json"
    done
    export INSTALLER_SHA256=$(jq -er .setup "$work/setup.json")
    export PC99_SHA256=$(jq -er .pc99 "$work/setup.json")
    export PI5B_SHA256=$(jq -er .pi5b "$work/setup.json")
    /usr/bin/timeout -k 10 300 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::keyboard --nocapture
    TRANSFER_RAW="$work/legacy.raw" make GUEST_OS=none unpack-installer-transfer
    cmp "$work/installer.raw" "$work/legacy.raw"
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Results

* The [three raw outputs](images) matched the independent manifest.
  The old and new setup outputs were identical. A [fresh boot](keyboard.json)
  cancelled both choices without writes and verified the [PC](verified-pc99.png)
  and [Pi](verified-pi5b.png) virtual targets after keyboard confirmation.
* The separate [standard pair](../usb-transfer/package2.json) passed
  verification and setup extraction. The [hashes](SHA256SUMS) match
  the earlier [standard keyboard run](../usb-transfer/full/result.json).
  The [GPT check](gpt.txt) passed. The [private archive](package.sha256)
  includes the stripped receiver, four transfer files, operator instructions,
  prior QEMU receipt and extraction receipt. No binaries are included here.
* [CLI tests](finalcli.gz) use synthetic frames for malformed input,
  profile rejection, wrong pins and sizes, symlinks, existing output,
  unsafe directory permissions and failure in an unselected final stream.
  [Legacy extraction](legacy.gz) and [management](finalmgmt.gz) passed.
  The initial [keyboard](keyboard.gz) and [management](management.gz)
  builds failed on a moved private import. [Policy](policy.gz) and the
  first [host run](host.gz) rejected module order. Both were corrected.
  Exit codes are stored alongside compressed logs.

This is a private diagnostic kit. No public redistribution review,
installed cluster, persistent SSH, boot on Pi hardware or physical
installation is established. No OS runtime code changed.

On fresh extraction, the [operator commands](operator.gz) passed and
the setup file compared equal to the standard image. The corrected
[policy](policy2.gz) and [host](finalhost.gz) runs passed with 737
xtask library tests and 207 ignored. Management passed 38 and ignored
62. The keyboard case above ran separately.
