# Monitor the installed PC from private SSH setup

[Checks](criteria.txt) · [Initial source](base) · [Physical acceptance](https://github.com/jordanhubbard/agentos/issues/468)

Menu choice 4 now includes an installed PC boot. The manager stays up
between writing the target and collecting its display. The authorized
key grants a root shell on the separate management machine. No private
key or management service is installed on the PC or Pi.

## Rehearsal

Use the [SSH menu prerequisites](../ssh-menu/), including the Arm virt
inputs, standalone rebuilds, private scratch, KVM and the pinned module
and firmware set. Set SSH_MENU_OUT to an absent path under a private
owned directory outside the checkout. The sample answers apply only to
regular files and disposable QEMU disks.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
unset MGMT_PUB INSTALLER_PRIVATE_EXPORT
export SSH_MENU_OUT="$(mktemp -d)/setup"
make GUEST_OS=none install-media < docs/qualification/jan01/ssh-monitor/answers
make GUEST_OS=none test-ssh-menu
make GUEST_OS=none test-keyboard-menu
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The write stage boots a fitted x86-64 setup disk with no COM port.
QEMU restricts network forwarding to a local ephemeral SSH port.
The harness checks the Linux capacity reports and payload declarations
against independent inputs. It challenges queued confirmation and
cancels before writing both virtual USB disks over pinned SSH.

The manager syncs and detaches the PC disk. The trusted host checks the
manager's open descriptors before and after detaching. It boots that
same backing file read-only in a q35 EPYC-Milan-v2 TCG machine with
neither NIC nor COM. The host verifies the disk hash and inode across
the handoff. The operator retains root on the manager across the PC
boot, then removes the authorized key in RAM and verifies that a new
login is denied. Booting the original manager disk restores the key.

The [display transport](../usb-stay/) and [two collectors](../usb-combined/)
use QMP and virtual USB serial adapters. Both PC frames must match
the initial 64-bar raster. Two boots of an independent Cortex-A57 Arm
virt VM exercise the second collector across display disconnect. This
Arm VM uses separate admission media. It does not execute the Pi disk.
The host controls both sources and can fabricate evidence. An unchanged
raster cannot establish continued execution. This test supplies neither
external fencing nor physical capture hardware evidence. The original
direct TAP test still independently requires carrier loss and recovery.

## Replay without credentials

Use the recorded [prior menu pins](../ssh-menu/fitted/result.json).
The trust assumption is that the repository and its original receipts
are intact. The replay checks the archived frames and serial streams.
It cannot repeat disk ownership, boot or login checks without live VMs.

```sh
root=$PWD/docs/qualification/jan01
pins=$root/ssh-menu/fitted/result.json
export PC99_BYTES=136315904 PI5B_BYTES=251660288
export PC99_SHA256=$(jq -er .pc99_sha256 "$pins")
export PI5B_SHA256=$(jq -er .pi5b_sha256 "$pins")
export SSH_SETUP_SHA256=$(jq -er .sha256 "$pins")
export INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$pins")
MGMT_RESULT="$root/ssh-monitor/verified" make GUEST_OS=none check-installer-monitored
```

To repeat a live run on that same private enrollment, also set
INSTALLER_OUT to its current directory, INSTALLER_SHA256 to the
independent base_sha256, SSH_SETUP_RAW to ssh-setup.raw, SETUP_BYTES to
201327104 and MGMT_RESULT to a fresh path. Run
`make GUEST_OS=none test-installer-monitored`. For another enrollment,
replace **all** sizes and pins from the corresponding trusted build.

## Results

[Before](before.gz) had no monitored loopback target. The first
[pilot](monitor.gz) used the original two readers. The [repeat](verified.gz)
also recorded the pre-write manager ID, checked it against the observer,
bound both target declarations, and ran the combined reader. It took
5.922 seconds to detect the PC raster after launching the PC in this run.
This excludes installation, USB handoff and SSH transport.
Both [UART captures](verified/combined.json) held 3029 bytes.
The [archive replay](replay.gz) passed. Five independent copies failed
as expected after the following changes.

| Change | Rejection |
| --- | --- |
| Replace frame 1 with frame 0 | [Frame offset and schema](swapped.gz) |
| Append X to a2 | [Arm serial mismatch](altered.gz) |
| Copy display ID into the Arm ID | [Collector identity](crossed.gz) |
| Replace manager.id with the zero UUID | [Manager continuity](wrongmanager.gz) |
| Increase PC bytes in attached by 512 | [Target identity](wrongdisk.gz) |

The [new enrollment](minimum.gz) used a 128 MiB setup drive and
66 MiB and 96 MiB targets. Both target declarations and sector counts
[matched](minimum/attached). The PC [raster](minimum/display.json)
appeared after 5.393 seconds. Both sizes produced identical initial
pixels, checked independently by hashing the decompressed pc.ppm.gz.
Substituting the second frame from this other build still failed
[session validation](crossbuild.gz). The general result field
same_inodes_checked refers to the separate two-disk persistent-pair
test and is false here. The PC-only check runs in
[boot_usb](../../../../xtask/tests/management/display.rs) and
[observe](../../../../xtask/tests/management/stay.rs).

[Host checks](host.gz) passed with 734 Rust tests and 206 ignored.
[Management](management.gz) passed 38 with 62 ignored. The explicit
[SSH menu integration](menu.gz) passed in 165.92 seconds and the
[local menu suite](keyboard.gz) passed 3. See [tool versions](versions).
No target binaries changed and no physical or new OS isolation
qualification follows from these host harness checks.
