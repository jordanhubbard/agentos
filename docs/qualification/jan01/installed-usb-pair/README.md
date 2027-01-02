# Installed PC99 and Arm virt disks through runtime and USB management

[Criteria](criteria.txt) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Scenario](../../../../xtask/tests/management/primary.rs) ·
[USB path](../../../../xtask/tests/management/usb_progress.rs)

The [primary pair test](../primary-placement/) exercised installed
media over the runtime managers. The [USB client test](../usb-placement/)
used a separately staged Arm disk. Here one local keyboard installer
writes both disposable USB targets. The original open files stay held
until all five management boots have ended.

1. Boot the pinned local installer without networking. Cancel once on
   each board, then type the corresponding serial confirmation. Require
   zero cancelled write bytes, full scans, writes and final disk digests.
2. Use the PC serial socket and Arm PL011 via the private PTY bridge
   with two SSH runtime managers. Repeat in a fresh directory on the
   same disks, discard successful submission replies and reconcile.
3. After both pairs exit, link the installed Arm disk into a private
   USB test directory on the same filesystem. Boot it read-only with
   the pinned virt firmware. A separate x86 setup VM drives the emulated
   FTDI adapter. Use its current SSH boot ID and the operator journal.
   Verify six replies, retirement, inspection and offline history.
   Require a distinct fifth manager.

The client never substitutes the prebuilt Arm disk on this path.
Only the installed file is linked. Verify device number, inode and
full digest against the still-open original before and after the USB
boot. The [replacement test](../../../../xtask/tests/management/installed_arm.rs)
checks an identical empty replacement, a symlink and changed bytes.
The PC overlay is ephemeral. This is continuity of boot media across
fresh executions. It demonstrates neither running state transfer nor
durable guest changes.

## Repeat

Use a Linux KVM host with QEMU x86 and Arm TCG. Follow the
[control setup](../ssh-cold/) through creation of a fresh private
SSH_MENU_OUT and keep MGMT_DEPS, USB_MODULE and compact profile.
The setup image grants root. Keep it and its operator key private.
Set kit to the [primary keyboard kit](../primary-install/) directory.
This run used its four pinned files with no loose Arm target disk.

    set -eu
    umask 077
    pins="$PWD/docs/qualification/jan01/primary-install/SHA256SUMS"
    (cd "$kit" && sha256sum --strict -c "$pins")
    file="$SSH_MENU_OUT/result.json"
    jq -e '.passed and .pi_uart_control and .setup_bytes == 201327104' "$file"
    export SSH_SETUP_RAW="$SSH_MENU_OUT/ssh-setup.raw" SETUP_BYTES=201327104
    export SSH_SETUP_SHA256=$(jq -er .sha256 "$file")
    export USB_INSTALLER_OUT="$SSH_MENU_OUT/current"
    export USB_INSTALLER_SHA256=$(jq -er .base_sha256 "$file")
    export USB_INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$file")
    export INSTALLER_OUT="$kit" PRIMARY_OUT="$kit"
    export INSTALLER_SHA256=$(head -c64 "$pins")
    unset PC99_ADMIT_DISK USB_ADMISSION_INPUT MGMT_ARM MGMT_PUB
    logs=$(mktemp -d)
    MGMT_RESULT="$logs/live" taskset -c 0,2,4,6 make GUEST_OS=none test-installed-usb-pair
    MGMT_RESULT="$logs/paired" taskset -c 16,18,20,22 make GUEST_OS=none test-primary-placement
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Use available CPUs and fresh result paths. The Make targets write
only to private host files. No physical disk, serial device, Pi 5
firmware boot, HP console or external network is exercised.

## Results

[Tools, baseline and CPU topology](versions). The [control build](build.gz)
verified the PC display and Arm virt UART over SSH. The combined test
started after successful rotation using pins from rotation/result.json
and current-check/SHA256SUMS. The final setup manifest gives the same
pins. The build and initial regressions partly overlapped. Host CPU
lists below refer to this Linux host and are not portable recommendations.

The [combined run](live.gz) on 0,2,4,6 completed in 133.80 seconds.
The [keyboard result](live/keyboard/result.json) recorded zero cancelled
writes on both targets. The [initial identities](live/keyboard/identity.json)
match the [final identities](live/second/identity.json). The Arm
device and inode also match the [USB attachment](live/usb/identity.json).
The [summary](live/result.json) lists five unique management boots.
The 14 Arm replies in that summary are per runtime boot. The
[USB result](live/usb/result.json) accounts for six additional replies.

| Management path | Before | After | Independent capture |
|---|---:|---:|---|
| First runtime | 584 | 13408 | [Arm](live/runtime/wire.tx) and [PC](live/runtime/pc.serial.gz) |
| Withheld replies | 1321 | 6814 | [Arm](live/second/wire.tx) and [PC](live/second/pc.serial.gz) |
| USB setup | 879 | 14449 | [Arm](live/usb/wire.tx) and [history](live/usb/history.json) |

The separate ordinary paired regression on 16,18,20,22 failed twice.

* [First attempt](paired.gz) timed out in the second PC submission
  after [8,048,702 µs](timeout/targets.json). The [first serial sample](timeout/timeout-0.serial.gz)
  did not yet show retirement. [Inspection](timeout/timeout-0.json)
  recovered the receipt, and the [second sample](timeout/timeout-1.serial.gz)
  showed retirement. [Later inspection](timeout/timeout-1.json)
  recovered the same receipt. The original submission remains failed.
* [Second attempt](repeat.gz) stopped on the first [Arm submission](short/arm-submission.json).
  The manager timed 500,147,162 ns and the counter reached 2671 from 97.
  It did not reach 4096. No placement success was returned.

The successful USB test cannot establish reliability across host loads
or CPU types. No deadline or progress threshold changed. Neither failure
establishes a cause. The [refusal replay](../../../../xtask/tests/management/installed_pc.rs)
requires the failed statuses and the distinct serial observations.

[Ordinary USB submission](submitted.gz) and [USB manager loss](loss.gz)
passed with the separate loose Arm release image on CPUs 8,10,12,14.
The [loss receipt](manager-loss.json) records 32,245 µs to reap the
target. These two checks preserve the previous USB launch path.

An [initial host invocation](affinity.gz) specified unavailable CPUs
32–47 and exited before Make. [Host checks](host-final.gz) on 24–31
passed with 754 xtask tests and 214 ignored. The [management suite](complete.gz)
passed 56 with 83 ignored. It reads both runtime captures, opens
the USB journal with the CLI, verifies its receipt against the wire and
checks the five manager IDs and disk identities. Replaying archived
records cannot authenticate their origin or prove a live inode check.
The explicit VM scenarios above are separate from these unit counts.
The disposable operator key and its setup images were removed.

A [third ordinary regression](ordinary.gz) on CPUs 0,2,4,6 passed in
119.61 seconds with [four distinct boots](ordinary.json). This leaves
one success in three ordinary attempts, alongside the single combined
pass. The two failures above remain evidence against a reliability claim.
