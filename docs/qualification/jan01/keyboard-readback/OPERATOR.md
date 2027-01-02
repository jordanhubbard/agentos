# Rehearse both keyboard targets from one private archive

This procedure uses disposable QEMU disks on Linux x86-64. It does
not accept a physical device. Neither setup archive contains SSH
enrollment. For separate private management media see the
[SSH menu](../ssh-menu/). Keep these files private.

## Inputs

Use the agentOS checkout containing this target with its locked Rust
dependencies available offline. The lab used KVM for setup, QEMU
x86-64 and AArch64 TCG for target checks, OVMF, GNU tar and coreutils,
GPT fdisk, sfdisk, fsck.fat and jq. See [versions](versions).
Use a private local filesystem, a short absolute TMPDIR without commas,
and room for the expanded images. Allow at least 33 GB for the fitted
profile. Use the same Linux user for all steps.

Set KIT to the absolute path of your private rehearsal directory.
The named files in [SHA256SUMS](SHA256SUMS) are the two
[reviewed archives](../verified-media/) renamed writer.tar and
fitted.tar plus virtboot.bin. The reader is the pinned
[standalone Pi build](../usb-rebuild/) output virtboot/u-boot.bin.
Keep it separate from the setup and target disks. Check the pins
from a trusted checkout independently of your copy.

| Archive | x86 UEFI setup | PC99 diagnostic | Pi 5B diagnostic |
|---|---:|---:|---:|
| writer.tar | 134217728 | 136315392 | 251659776 |
| fitted.tar | 8000000000 | 8000000000 | 16000000000 |

## Run

From the checkout root, use the following for the smaller archive.
For the full rehearsal change writer.tar to fitted.tar. Create a fresh
output for every test.

    set -eu
    umask 077
    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    pins="$PWD/docs/qualification/jan01/keyboard-readback/SHA256SUMS"
    (cd "$KIT" && sha256sum --strict -c "$pins")
    unset TRANSFER_DIR TRANSFER_SHA256 TRANSFER_SETUP_BYTES PC99_BYTES PI5B_BYTES
    unset AOS_PC99_DISPLAY AOS_PI_CONTROL
    export PI_READER="$KIT/virtboot.bin" KEYBOARD_ARCHIVE="$KIT/writer.tar"
    run=$(mktemp -d)
    export MGMT_RESULT="$run/evidence"
    echo "$MGMT_RESULT"
    make GUEST_OS=none test-installer-written-targets
    jq -e '.passed and .scratch_removed and (.physical == false) and
      (.targets.pc99.boots == ["desktop-port","desktop-usb"]) and
      (.targets.pi5b.payload_executed == false)' "$MGMT_RESULT/result.json"

The target pins the private archive before reading its four fixed
transfer members. It does not execute the bundled host tools. For
the equivalent loose transfer, unset KEYBOARD_ARCHIVE and provide
the original absolute TRANSFER_DIR, trusted TRANSFER_SHA256 and all
three independent sizes as in the [transfer instructions](../fitted-transfer/OPERATOR.md).

Require the outer command and result to pass. The keyboard/result.json
file alone only covers the writes. Preserve failed logs. The targets
directory can contain private firmware and FAT copies. Do not publish
it wholesale. The Arm test deliberately checks cross-board refusal
and reads the Pi image without jumping to it. No physical operation,
Pi execution, SSH deployment or cluster join is authorized by this test.
