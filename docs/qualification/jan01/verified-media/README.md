# Reproducing the private keyboard archives

[Acceptance criteria](criteria.txt) · [Build environment](environment.txt) · [Archive hashes](archives.sha256) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

Two checkout paths on one Linux x86-64 host produced identical private.tar
files for each of [fitted](fitted.sha256) and [compact](writer.sha256).
Both contain the same stripped receiver. The previous [20 bytes of
difference](../fitted-inventory/receiver.diff) were in the GNU build ID.
Stripping after linking retained that difference. The two exporters now
disable dev debug info and incremental compilation in a dedicated Cargo
output directory. Both linked files match before stripping and retain build
ID 43ccbb6a31ad567a1a3c819db5c6c9bd07ab3977 after stripping. This measures
the combination of flags. The ordinary media-unpack and historical readback
builds are unchanged.

## Repeat

Use two independent checkouts of this revision with the same vendor
inputs, offline crate cache, toolchain and static C dependencies as the
[fitted rehearsal](../fitted-inventory/). Use the exact retained transfers.
Regenerating a disk can change GPT identifiers and needs separate review.
The first three lines of
environment.txt identify the integration commit and parents before the
exporter change. Run the following in each checkout. Set FITTED and
COMPACT to the absolute paths of the respective approved transfer
directories and OUT to a fresh absolute directory per checkout. Use a
trusted copy of the recorded pins. A matching digest alone gives no
information about who supplied the archive.

    set -eu
    umask 077
    e=docs/qualification/jan01/verified-media
    test -e Cargo.lock || cp "$e/receiver-cargo.lock" Cargo.lock
    cmp Cargo.lock "$e/receiver-cargo.lock"
    export CARGO_BUILD_JOBS=6 CARGO_NET_OFFLINE=true
    mkdir -m700 "$OUT"
    TRANSFER_DIR="$FITTED" PRIVATE_OUT="$OUT/fitted" \
      TRANSFER_SHA256=dbe81f0edd491fb9cb94c76a07c59dc88d00b097a1f295ef370b207049eb4515 \
      REHEARSAL_SHA256=f11c9b7ec1fa81917fa8fb3515190b69cb404d5defcd088b34bdf84cc40f2bde \
      make GUEST_OS=none export-fitted-rehearsal
    TRANSFER_DIR="$COMPACT" PRIVATE_OUT="$OUT/writer" \
      TRANSFER_SHA256=5d2f2b445c3f16d5990556411209c83b7216556baedb66b706672643f26ca7fc \
      REHEARSAL_SHA256=f5bec0cef2bdbc72ce5fdada7d616167a0a726ec172ba4b509b2a5481b54ed52 \
      make GUEST_OS=none export-writer-rehearsal

Compare each pair with `cmp`. For each verified archive, extract into a
new private directory, run `sha256sum --strict -c SHA256SUMS` there and
compare the trees with `diff -qr`. Logs one-* and two-* cover the initial
builds without the optional outer check. On the final recipe, accepted
and second-accepted cover fitted, first-writer and accepted-writer cover
compact. All four pinned runs matched the original corresponding bytes.
No cross-host or cross-toolchain claim follows.

Using the fitted outer pin for compact failed before publication and left
an empty directory (refused, Make exit 2). An explicit empty string,
a single zero, 65 digits, uppercase, colon and newline inputs all failed
the format check (bad-1 through bad-6). A one-bit change at offset 127 of
the compressed setup file in a private copy preserved its length. The
receiver rejected that copy with a hash mismatch and left no staged or
final disk (corrupt, exit 1).

## Regression checks

The [fitted guide](../fitted-inventory/START.md) rebuilt the source
programs and verified all three raw files under guide.gz. Allow at least
33 GB for unpacking plus separate QEMU test scratch on a Linux KVM host. To exercise the
second archive from the first checkout, set SECOND to its verified
extraction directory and RESULT to a fresh absolute results path.

    TRANSFER_DIR="$SECOND/transfer" TRANSFER_SETUP_BYTES=8000000000 \
      PC99_BYTES=8000000000 PI5B_BYTES=16000000000 MGMT_RESULT="$RESULT" \
      TRANSFER_SHA256=dbe81f0edd491fb9cb94c76a07c59dc88d00b097a1f295ef370b207049eb4515 \
      taskset -c 8,10,12,14 make GUEST_OS=none test-installer-transfer
    cmp "$RESULT/result.json" "$SECOND/tested.json"

    make -j4 GUEST_OS=none test-host test-media-unpack
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-primary-inspection-replay test-primary-pressure-replay test-primary-host-replay

Host and management checks passed before and after adding the optional
digest check. The final runs include 754 xtask library passes (214 ignored),
two media CLI passes and 65 management passes (87 ignored). The replay
checks retain the earlier placement failures. They do not rerun KVM.

The [fresh keyboard receipt](keyboard.json) matches the second fitted
archive's tested.json byte for byte. QEMU ran the x86 setup for the
test (226.42 s including harness work). Cancelling each selection wrote
zero bytes. Both confirmed writes matched the full expected disk hashes
on readback. CPU affinity above records this host's allocation.

This covers diagnostic images on scratch disks. Neither target disk was
booted in this test. These kits provide no SSH enrollment, resident
management or cluster join. No physical write, release approval, or
physical platform qualification follows. The private archives and raw
images are excluded from Git.
