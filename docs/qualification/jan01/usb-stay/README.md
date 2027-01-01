# Keep the setup station online during the installed PC boot

[Criteria](criteria.txt) · [Disk release and observer checks](../../../../xtask/tests/management/stay.rs) · [Frame transport](../../../../xtask/tests/management/display.rs) · [Physical scope](https://github.com/jordanhubbard/agentos/issues/468)

A separate x86 Linux management VM stays up while the disk moves to a
second x86 VM. Both use **no COM port**. The setup station grants full
administrative SSH access to its enrolled key. Its root shell controls
the manager only. The installed PC has no NIC or SSH credentials. The
trusted test host alone sees QMP and emulates the external display
capture source. The host retains all authority over both VMs.

The [no-COM rehearsal](../usb-no-com/) describes the machines, USB disk
checks and diagnostic pattern. This variant keeps the installer running,
syncs the drives, removes the PC USB device and requires sdb to disappear.
The harness checks that the QEMU manager process held the PC backing
inode and no longer has a matching descriptor before launching the PC.
The host retains the original descriptor through a read-only USB boot
and checks identity and digest on both sides. These observations depend
on a trusted host, its procfs and the isolated single-manager lab. They
are insufficient as fencing for shared storage.

The frame path in this lab is

    target VGA -> test host QMP -> agentos-console --pack-display
    -> persistent host socket -> QEMU USB serial -> FTDI driver -> agentos-debug
    -> pinned SSH -> private frames -> agentos-console --extract-display

The manager boot ID must survive a direct TAP interruption and disk
transfer. Use the **collector session ID** for MGMT_MANAGER during USB
extraction. The manager's Linux boot ID is different. An operator must
obtain packet digests from the trusted sender. A fresh salt distinguishes
two packets even if their pixels are identical. This detects byte changes
against those receipts. It cannot authenticate who produced the pixels
or establish continued progress on the target. No capture card or
physical serial link has been exercised. Never mix UART logs with this
binary display stream.

## Reproduce on an isolated Linux QEMU host

Use the private [fitted setup recipe](../usb-ssh-fit/) through rotation
and its trusted PC99_SHA256 and PI5B_SHA256 exports, plus the exact
[direct_lab function](../../dec31/usb-direct/). Keep the 8 GB and 16 GB
target capacities. Provide private local scratch on a Linux filesystem.
No host block device or external network is required.

    MGMT_RESULT="$work/stay" direct_lab PC99_SHA256="$PC99_SHA256" \
        PI5B_SHA256="$PI5B_SHA256" SSH_SETUP_RAW="$SSH_SETUP_RAW" \
        SSH_SETUP_SHA256="$SSH_SETUP_SHA256" SETUP_BYTES="$SETUP_BYTES" \
        make GUEST_OS=none test-installer-stay

The key is removed in RAM after the two reads. A new login with it must
fail. A cold boot from the same image restores its enrolled key. Retire
superseded images and protect all copies as private server credentials.

## Prepare a packet independently

Use a new path in a trusted, private directory on a Linux capture host.
The input is exactly a 1920×1080 RGB P6 file. The packet has the same
encoding as management-send-display and a maximum size of 1 MiB.
A fresh salt makes the packet digest unique even for repeated input.

    umask 077
    export MGMT_PACKET="$work/display.packet" MGMT_PPM="$work/display.ppm"
    make -s GUEST_OS=none management-pack-display >"$work/sender.json"
    echo "$(jq -er .packet_sha256 "$work/sender.json")  $MGMT_PACKET" | sha256sum -c -

The pack command creates a private regular file with exclusive publication.
It never opens a serial device. Retain the JSON independently of the
manager. For a transport with no record boundaries, submit one packet at
a time, wait for the collector's exact byte count, then fetch and verify
the private archive before sending another. Treat overflow, a skipped
range, a truncated packet or a collector restart as a failed capture.
The test uses a new session with no initial data and waits up to 60 s
per packet. Session IDs describe the collector lifetime, not the PC boot.

## Retained failures

The [first run](first/result.json) used management-send-display with
a short-lived Unix connection to the emulated USB adapter. Only 4,464
of 53,420 bytes appeared within the deadline. A successful local write
cannot establish collector receipt. The follow-up holds a single connection
until both packets are received and validated, using the same packet
encoder. This change also adds packet staging and verification, so the
trial does not isolate the cause of the first failure. The first build of
the separate pack CLI test lacked a PermissionsExt import. The compiler
failure is retained in pack.log.gz, with the corrected run in pack2.log.gz.

## Regression scope

The standalone [packet receipt](pack/sender.json) uses the archived
no-COM PC frame as input. A compressed copy of the packet is retained.
The CLI and host suites ran with the final encoder. The host run passed
718 focused tests with 195 ignored. The management integration binary
passed 31 default tests with 47 ignored. The separate [display
installation regression](previous2/result.json) used the compact EFI
writer and regular socket sender. It verified two installer and two
runtime frames after the transport change.

    make GUEST_OS=none test-management-display
    cargo test --locked --offline -p xtask --bin agentos-console
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host

For the compact regression follow the original [display lab](../../dec31/ssh-display/).
No native agentOS, firmware or kernel source changed.

## Live result and offline replay

The [second run](second/result.json) reached the menu in 5.148 s and
finished in 143.315 s. The [same management boot](second/observer.json)
was accessible as root before and after the target boot. A subsequent
login failed after key removal. The [first diagnostic pattern](second/display.json)
was observed 5.355 s into PC launch including polling. Both
[SSH captures](second/frames.json) contained 53,420 packet bytes, at
offsets 0 and 53,420 with no loss. Their packet digests differ. Both
decoded images match the independent PC diagnostic PPM digest in the
no-COM run. This is evidence for two snapshots, not a video rate,
continuous connectivity or a heartbeat.

From the repository root, replay the archived frames without keys,
QEMU or network access.

    MGMT_RESULT="$PWD/docs/qualification/jan01/usb-stay/second" make GUEST_OS=none check-installer-stay

The replay requires contiguous headers and equal session identity and
checks all 8,192 diagnostic pixels per frame. It rejects using the Linux
boot ID in place of the collector session or substituting the other
packet's digest. A separate negative run copied the first archive over
the second in private scratch and correctly exited 2 on the missing
continuation header. See bad.log.gz. Protect the receipts separately
when checking untrusted media. An attacker who can replace all files
can replace the expected hashes too.
