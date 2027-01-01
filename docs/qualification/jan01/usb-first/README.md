# Independent first screen for the no-COM PC rehearsal

[Criteria](criteria.txt) · [Capture](../../../../xtask/tests/management/display.rs) · [Replay](../../../../xtask/tests/management/stay.rs) · [Physical scope](https://github.com/jordanhubbard/agentos/issues/468)

In the [previous handoff](../usb-stay/), the first matching diagnostic
screen and the first transport sample both used usb-runtime-source-0.ppm.
The later QMP dump overwrote the first before the harness read it for
display.json. Both SSH transfers were individually verified, but that
record cannot independently establish equality to the initial screen.

The harness now uses a separate QMP path for the initial capture, saves
pc.ppm and hashes those bytes before starting the transport. The two
subsequent samples use their original paths. Each sender and receiver
digest must match the initial full 1920×1080 P6 file. This equality is
specific to the static USB PC diagnostic. It would be inappropriate for
a changing installer menu. Distinct packet salts allow identical frames
to travel with separate transport digests. Their equality cannot
demonstrate progress or prove that the capture source is authentic.

## Reproduction

Use the [same private fitted setup and direct_lab command](../usb-stay/)
with a fresh MGMT_RESULT for test-installer-stay. The Linux manager
boots under QEMU on an isolated TAP. Only disposable files serve as
target disks. Preserve the whole result privately. No enrollment keys
are required to replay the subset archived here.

From this checkout, run the following with the cached dependencies.

    set -eu
    export MGMT_RESULT="$PWD/docs/qualification/jan01/usb-first/live"
    work=$(mktemp -d)
    gzip -dc "$MGMT_RESULT/pc.ppm.gz" >"$work/initial.ppm"
    echo "$(jq -er .frame_sha256 "$MGMT_RESULT/display.json")  $work/initial.ppm" | sha256sum -c -
    rustc --edition 2021 docs/qualification/jan01/usb-no-com/check.rs -o "$work/check"
    "$work/check" "$work/initial.ppm"
    make GUEST_OS=none check-installer-stay

The first commands validate the retained initial file independently.
Make checks the recorded digest against both decoded packets and the
existing session, link, continuity, pixel and revocation evidence.
Protect trusted evidence separately from the capture location. Rewriting
all expected hashes and evidence together is outside this check.

## Regression

In a scratch copy of the previous usb-stay/second directory, replace
only display.json's frame_sha256 with 64 zeros. Set MGMT_RESULT to
that copy and run the same Make replay. The [previous reader](before.gz)
accepted it. The [new reader](after.gz) exits 2 on the first snapshot.
The unmodified [older capture](archived.gz) still replays. Its first
screen cannot be recovered retroactively.

The management binary passed 32 enabled tests with 47 ignored
([unit](unit.gz)). The [host suite](host.gz) passed, including 718
xtask library tests with 195 ignored. Run these separately from
the ignored live and replay tests.

    cargo test -p xtask --locked --offline --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Matching keyboard kit

The separately stored [credential-free kit](../usb-transfer/) was
[verified](kit.gz) using the published repository manifest digest.
It has a different setup disk from the private SSH station. Its board
images must match this run by raw digest and exact capacity. To check
both, set TRANSFER_DIR to the four-file transfer directory and
MGMT_RESULT to the archived live directory above.

    unset PC99_BYTES PI5B_BYTES
    export TRANSFER_SHA256=$(jq -er .evidence.transfer.manifest_sha256 docs/qualification/jan01/usb-transfer/package2.json)
    make GUEST_OS=none verify-installer-transfer
    jq -es '.[0].disks as $d | .[1].media as $m |
      all(["pc99","pi5b"][]; . as $b |
        [$m[] | select(.name == ("agentos-"+$b+".raw.zst")) | {bytes,sha256}] == [$d[$b]])' \
      "$MGMT_RESULT/result.json" "$TRANSFER_DIR/media.json"

## Live outcome

The [fresh run](live/result.json) reached the menu at 5.252 s and
finished at 147.208 s. Both full disk readbacks passed and matched
the keyboard kit. After disk release the separate PC VM showed all
64 bars at 4.364 s including polling. Both 53,420-byte packets matched
the [first raster](live/display.json), with zero gaps. The same
[SSH station](live/observer.json) allowed root before and after the
PC boot and denied a new login after key removal. The [offline
replay](offline.gz) also passed. These are QEMU observations. The
Pi image was written and verified without executing Pi firmware.
No physical operation, native OS change or installed SSH claim.
