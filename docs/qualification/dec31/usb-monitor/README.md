# Keep the USB console across SSH disconnects

For a previously enrolled export, see [offline requalification and USB pressure](../usb-pressure/).

[Criteria](criteria.txt) · [Operator prerequisites](../usb-gateway/) ·
[Trust](../../../TCB.md) · [Reader](../../../../tools/management/debug.c) ·
[Tests](../../../../xtask/tests/management/usb_boot.rs) ·
[Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The private Linux USB manager can collect an independent target's console
while the operator is offline. Keep the manager powered on and separate
from the target. This feature uses the existing operator root account.
The manager does not send application data to the target. The same
receive-only wiring constraints as the [short reader](../usb-gateway/)
apply. Use only the isolated emulator setup until physical review.

## Lab operation

Use the enrolled operator key and pinned host key with SSH -T, no
agent or forwarding. Load the two optional modules once as described
in the prerequisites. Run this on the manager through SSH without a PTY.

    agentos-debug AOS-LAB --collect

AOS-LAB identifies the emulated adapter. A successful launch only starts
the process. Confirm a live snapshot from a second SSH command before
starting the target. Run the following on the build host with MGMT_PORT
set to the manager's isolated loopback port, MGMT_IDENTITY pointing at
the operator key and MGMT_KNOWN_HOSTS at the pinned known_hosts file.
Use absolute paths. The bundled client connects to root@127.0.0.1.

    umask 077
    archive=$(mktemp -d)
    unset MGMT_PREVIOUS MGMT_PREVIOUS_SHA256
    MGMT_ARCHIVE="$archive/first" cargo run --locked --offline -p xtask --bin agentos-console
    MGMT_PREVIOUS="$archive/first" MGMT_ARCHIVE="$archive/second" cargo run --locked --offline -p xtask --bin agentos-console

For a time series use a new directory name with --watch. Audit it with
the same sample count and starting cursor. A frame has one JSON line
followed by opaque bytes. Do not print raw target bytes to a terminal.

    export MGMT_ARCHIVE="$archive/watch" MGMT_SAMPLES=5 MGMT_INTERVAL_SECONDS=2
    cargo run --locked --offline -p xtask --bin agentos-console -- --watch
    cargo run --locked --offline -p xtask --bin agentos-console -- --audit

## Gaps and recovery

* The manager retains the active and previous 1 MiB segments in RAM.
  The first frame reports discarded_bytes. Resumed frames also report
  skipped bytes since the cursor. These counters describe bytes read by
  Linux. They cannot detect losses before that point or authenticate a target.
* For this USB mode the wire field boot_id identifies a **collector
  session**. A target restart can occur within it. Replacing the reader
  changes this ID even if Linux did not reboot. The independent virtio
  management path still uses the Linux boot UUID.
* A nonblocking lock prevents two cooperating readers from changing
  the tty or draining competing streams. Snapshot requests require a
  live listener response and the same session identifier after reading.
  Root can bypass the lock or alter files. A response does not establish
  that a silent target is alive.
* Archive before stopping. Inspect the manager process list and terminate
  only the identified agentos-debug collector with TERM. On collector
  death or adapter removal, snapshots fail. Reconnecting alone does not
  restart it. Record a gap, recheck the adapter identity and launch again
  explicitly. Starting a new session removes the old in-memory segments
  and flushes pending input. Keep the old client archives. Start a new
  chain without MGMT_PREVIOUS. The previous cursor must be rejected.

## Repeat without hardware

Use the [gateway inputs](../usb-gateway/) with either verified capacity
pair. Include [the pinned compact EFI writer](../../dec29/paired-software/)
as MGMT_WRITER for the separate virtio service regression.

    work=$(mktemp -d)
    export MGMT_PROFILE=compact
    MGMT_RESULT="$work/usb" INSTALLER_PRIVATE_EXPORT="$work/private" make GUEST_OS=none test-installer-debug
    for i in 1 2 3; do cmp "$work/usb/uart$i" "$work/usb/capture$i" || exit 1; done
    MGMT_RESULT="$work/roles" make GUEST_OS=none qualification-management
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host

## Observations

The first test build failed on ambiguous vector element types
([compiler output](pilot.gz)). Using extend_from_slice fixed the test.
The [initial collector test](repeat/result.json) covered kill, restart
and normal stop. The [expanded run](client/result.json) also exercised
the production archive client and unplugged the background reader.
Two Arm virt boots delivered 3,029 bytes each at offsets 0 and 3,029.
After SIGKILL the old listener refused snapshots. A fresh session
rejected the stale cursor and returned the third 3,029 bytes at offset
zero. The raw frames matched each independent UART trace. No SSH
connection was needed during the target boots. A simultaneous one-shot
reader failed. Removing the adapter stopped publication and reattaching
did not resume it. The foreground disconnect test still passed.

Only the manager and disposable QEMU targets participated. No physical
device, native Pi 5 boot, installed target login or uninterrupted stream
is established. The Arm virt console came from a separate admission disk,
independent of the two diagnostic images written by the installer.

The production client's offline auditor accepted both 6,058 byte
sequences ([small](client-audit-check.gz), [large](full-audit-check.gz))
with zero skipped bytes. Combining the first frame of the small run
with the second frame of the large run at matching offsets failed
with [discontinuous cursor](mixed-check.gz). For reproduction, extract
the run's logs.tar.gz under a private directory with umask 077.
Copy frame1 and frame2 into an empty mode 0700 directory as 000 and
001 with mode 0600. Set MGMT_ARCHIVE to that absolute directory,
MGMT_SAMPLES=2 and run the --audit command above. Repeat in a separate
directory with the mixed pair and require a nonzero exit.

The [existing management regression](mgmt.gz) passed both full tests.
The four separate virtio roles retained wrong-host, wrong-key, forwarding,
revocation and replay denials. Arm and PC runtime SSH survived target
restarts. The virtio test rotated through 3,145,901 bytes, detecting
2,097,152 bytes discarded. It also refused two snapshots with the
collector paused and recovered pending data on resume. This exercises
the shared storage path, not FTDI throughput at saturation. The
[host](host.gz) focused suite passed 718 with 195 ignored, and the
[management binary](unit.gz) passed 18 active with 23 ignored by
default. The gateway and management end-to-end cases ran explicitly.

The [full-size test](full/result.json) passed in 157.25 seconds including
the 8 GB PC and 16 GB Pi virtual disk writes and checks. Two further
boots used that exact exported image, SHA-256
81c09894405500557d438560139faa043e0f3d084b34f251f631bc98b85bf36f.
Review of the [zero NIC](display-menu.png) and [two NIC](multi-menu.png)
screens confirmed offline operation and the ambiguous network warning
for two NICs. Both [single display](display-selection.png) and
[multiple NIC](multi-selection.png) Pi selections showed 16000000000
bytes required and no matching removable disk. Repeat with fresh
MGMT_RESULT paths and INSTALLER_OUT set to the private export,
using make GUEST_OS=none test-installer-console and
make GUEST_OS=none test-installer-multiple-nics. Inspect both PNGs.
Protect the export as a root credential. This repository contains
neither the private installer nor its operator key.
