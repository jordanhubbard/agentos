# Fitted SSH installer with three independent disk capacities

[Checks](criteria.txt) · [Implementation](../../../../xtask/tests/management/usb_boot.rs) · [Hardware scope](https://github.com/jordanhubbard/agentos/issues/468)

A fitted manager and the two destination disks can all have different,
nonstandard capacities. The [original direct test](baseline.gz) rejected
the PC at 136315392 bytes because the harness supplied hardcoded
8000000000 and 16000000000 byte evidence. The [same enrollment](plain.json)
now completes the two SSH writes, including the carrier fault.

Keep both independent expected sizes and disk hashes. Before sending
menu input over the direct link, the harness now reads both installed
payload declarations and both Linux sector counts through pinned SSH.
It checks each declaration byte for byte, matches each virtual device
capacity and rejects missing, extra or malformed rows. The manager's
answers are trusted for this preflight. The writer still checks the
selected drive identity, blankness, explicit serial confirmation and
readback. The host also checks both complete files independently.

## Reproduce

Use the [capacity inputs](../../dec31/usb-capacity/) and [private setup
prerequisites](../usb-ssh-fit/) on a Linux KVM host. Use the exact
[direct_lab function](../../dec31/usb-direct/) with no physical interface.
It drops privileges after creating a temporary network namespace and TAP.
The [compact disk inputs](../paired-media-trace/provision.json) here
exercise fractional final MiB sizes. Fresh GPT IDs can change hashes.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export BOOT_DISKS BOOT_RECEIPT MGMT_DEPS USB_MODULE MGMT_ARM
    unset INSTALLER_PRIVATE_EXPORT MGMT_PUB
    export PC99_BYTES=136315392 PI5B_BYTES=251659776 SETUP_BYTES=201327104
    export PC99_SHA256=$(jq -er .evidence.pc99.sha256 "$BOOT_RECEIPT")
    export PI5B_SHA256=$(jq -er .evidence.pi5b.sha256 "$BOOT_RECEIPT")
    work=$(mktemp -d)
    for gen in previous current; do
        INSTALLER_PRIVATE_EXPORT="$work/$gen" MGMT_RESULT="$work/$gen-check" \
            make GUEST_OS=none test-installer-usb || exit 1
    done
    export PREVIOUS_OUT="$work/previous" INSTALLER_OUT="$work/current"
    export PREVIOUS_SHA256=$(awk '/installer.raw$/{print $1}' "$work/previous-check/SHA256SUMS")
    export PREVIOUS_HOST_SHA256=$(awk '/host.pub$/{print $1}' "$work/previous-check/SHA256SUMS")
    export INSTALLER_SHA256=$(awk '/installer.raw$/{print $1}' "$work/current-check/SHA256SUMS")
    export INSTALLER_HOST_SHA256=$(awk '/host.pub$/{print $1}' "$work/current-check/SHA256SUMS")
    export SSH_SETUP_RAW="$work/ssh-setup.raw"
    MGMT_RESULT="$work/rotation" make GUEST_OS=none fit-installer-ssh
    export SSH_SETUP_SHA256=$(jq -er 'select(.passed).installer_sha256' "$work/rotation/result.json")

Pass the sizes explicitly. The network lab clears inherited variables.

    MGMT_RESULT="$work/live" direct_lab PC99_BYTES="$PC99_BYTES" PI5B_BYTES="$PI5B_BYTES" \
        PC99_SHA256="$PC99_SHA256" PI5B_SHA256="$PI5B_SHA256" \
        SETUP_BYTES="$SETUP_BYTES" SSH_SETUP_RAW="$SSH_SETUP_RAW" \
        SSH_SETUP_SHA256="$SSH_SETUP_SHA256" make GUEST_OS=none test-installer-combined

## Observations

* [Previous](previous-check.json) and [current](current-check.json)
  enrollments passed forwarded SSH installation. The [rotation](rotation.json)
  used three distinct manager boots with root PTYs and rejected other
  operator keys, wrong server pins, reverse forwarding and new logins
  after RAM removal. A cold boot restores the key from the manager disk.
  Protect and retire all copies separately. No private image or key is
  archived here.
* The [combined run](live/result.json) reached the menu in 5.210 s
  and finished in 30.066 s on QEMU. The [attached capacities](live/attached)
  were 266241 and 491523 sectors. [Link loss](live/link.json) broke SSH
  and recovery retained the manager boot ID. [Pasted confirmation](live/queued.gz)
  and [cancellation](live/cancel.gz) stopped before the blank check.
  Both [PC](live/pc99.gz) and [Pi](live/pi5b.gz) writes verified.
* The [COM-free PC](live/display.json) showed 64 bars in 5.647 s.
  Both [display frames](live/frames.json) matched its initial raster.
  The [manager](live/observer.json) retained root access through observation
  and denied a new login after revocation. Both [Arm UART streams](live/combined.json)
  matched the independent logs at 3029 bytes per boot. This Arm machine
  uses separate QEMU virt media. The Pi disk received a readback test
  only. The PC display uses a trusted host capture bridge. No physical
  device access, resident SSH service on either target, kernel change or
  new isolation claim.
* The [first compile](unit.gz) lacked the Context trait import.
  [Management](unitfinal.gz) then passed 38 with 55 ignored, including
  declaration, sector count and framing negatives. [Host](host.gz)
  passed 726 with 201 ignored and completed host integration.

## Repeat refusals and offline checks

Repeat the direct command with test-installer-fitted-write and a new
MGMT_RESULT each time. Change exactly one argument, leaving the trusted
manager pins unchanged. Each returned Make status 2 with the indicated
board error before selection or write. These failures do not measure
physical device behavior.

| Changed expectation | Declaration and sector counts | Result |
|---|---|---|
| PC99_BYTES=136315904 | [PC +1 sector](pc99-by.attached) | [refused](pc99-by.json) |
| PI5B_BYTES=251660288 | [Pi +1 sector](pi5b-by.attached) | [refused](pi5b-by.json) |
| PC digest set to Pi digest | [PC](pc99-sha.attached) | [refused](pc99-sha.json) |
| Pi digest set to PC digest | [Pi](pi5b-sha.attached) | [refused](pi5b-sha.json) |

Omitting both capacities from test-installer-enrolled-write on the
current compact enrollment selected the [8 and 16 GB defaults](default.attached)
and [refused](default.json) the mismatch. The [earlier standard run](standard.gz)
and [new subset](replay.gz) passed offline frame and UART checks. These
replays do not repeat the live write or preflight.

    for name in ssh-sized usb-combined; do
        MGMT_RESULT="$PWD/docs/qualification/jan01/$name/live" make GUEST_OS=none check-installer-combined
    done
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
