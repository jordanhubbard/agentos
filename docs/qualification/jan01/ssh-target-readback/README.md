# Rehearse both SSH writes and observe the installed PC

[Starting commit](base) · [Write criteria](criteria.txt) · [Observation criteria](online-criteria.txt) · [Physical follow-up](https://github.com/jordanhubbard/agentos/issues/468)

The host test combines the fitted SSH installer with the keyboard path's
same-file checks. It uses disposable regular files only. Keep the management
environment running separately to monitor the PC. Neither target contains
an SSH server. No target code changed.

## Run with fresh private credentials

Follow [SSH setup](../ssh-menu/) on Linux with KVM, QEMU, OVMF and a
private local filesystem supporting hard links. Use option 4 with the
[virtual sizes](../ssh-menu/answers). Preserve that build's successful
result.json independently as PIN. Set PI_READER to the absolute path of
the [Arm build](../usb-rebuild/) output virtboot/u-boot.bin. Keep the
operator key and both enrolled setup images private. Use short absolute
paths without commas. Retain the setup dependency environment.

```sh
set -eu
umask 077
unset INSTALLER_PRIVATE_EXPORT MGMT_PUB
export MGMT_PROFILE=compact PI_READER
jq -e '.passed and .diagnostic_only and (.physical == false)' "$PIN"
export INSTALLER_OUT="$SSH_MENU_OUT/current" SSH_SETUP_RAW="$SSH_MENU_OUT/ssh-setup.raw"
export INSTALLER_SHA256=$(jq -er .base_sha256 "$PIN")
export INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$PIN")
export SSH_SETUP_SHA256=$(jq -er .sha256 "$PIN")
export PC99_SHA256=$(jq -er .pc99_sha256 "$PIN")
export PI5B_SHA256=$(jq -er .pi5b_sha256 "$PIN")
export SETUP_BYTES=201327104 PC99_BYTES=136315904 PI5B_BYTES=251660288
export MGMT_RESULT="$(mktemp -d)/run"
make GUEST_OS=none test-installer-ssh-targets
```

Replay the retained reports and both capture packets without credentials.
This checks recorded assertions and frame content. It cannot repeat the
live SSH exchanges or disk operations.

```sh
MGMT_RESULT="$PWD/docs/qualification/jan01/ssh-target-readback/final" \
  make GUEST_OS=none check-installer-ssh-targets
```

## Observations

[Online](online/result.json) and [final](final/result.json) took 39.128
and 39.014 seconds inside the harness. Both reused the private test
enrollment corresponding to the [earlier receipt](../ssh-menu/fitted/result.json).
The second run includes replay in Make. Both archived directories also
passed standalone replay.

* Restricted loopback SSH reached a KVM UEFI installer without COM.
  The test checked capacities, queued input and cancellation before
  confirming each blank disk. See final/*.gz for the terminal exchanges.
* After release of the PC disk, a separate PC VM booted its USB image.
  [Observation](final/observer.json) and [access](final/access.json)
  share a manager boot ID. Root remained available across the boot.
  Two separately framed captures retrieved over SSH show the same
  [diagnostic raster](final/display.json). A static image cannot establish
  continuing progress. Wrong host and operator checks refused access.
  Removing the live authorized key denied new logins for that boot.
  Rebooting the original setup restores its enrollment.
* After shutdown, the test checked identities and whole disks before
  and after [two more PC boots and Arm readback](final/targets.json).
  The PC runs use TCG with emulated CPU feature limitations. Arm virt
  U-Boot hashed 2,825,196 payload bytes. It cannot execute the Pi board
  image in this test. See final/targets for compressed logs and displays.
  Physical USB, display capture, AMD firmware and Pi boot remain open.

## Controls and regressions

Each named run retains a compressed log and Make or command exit status.
The earlier write-only rehearsal (live) passed. Bad host pin (badpin)
and a Pi capacity one sector short (shape) failed as intended. An
all-zero firmware reader failed both before the observation extension
(reader) and after it (reject-reader). The latter recorded successful
SSH checks and frames but the [overall verdict](reject-reader/result.json)
remained false. Use a fresh MGMT_RESULT per attempt.

Original fitted loopback (original) and the independent PC and Arm virt
monitor (monitored) passed. The keyboard archive initially conflicted
with an inherited TRANSFER_DIR (keyboard). Clearing transfer and size
overrides and using the [archive procedure](../keyboard-readback/OPERATOR.md)
passed (keyboard-clean). The management test binary passed 78 with 96
ignored. The focused xtask library suite in make test-host passed 756
with 215 ignored. Ignored integration cases require separate invocations.
