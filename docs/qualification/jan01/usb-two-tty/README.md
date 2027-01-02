# One SSH manager for two target consoles

[Acceptance](criteria.txt) · [Harness](../../../../xtask/tests/management/dual_console.rs) · [Hardware scope](https://github.com/jordanhubbard/agentos/issues/468)

One private x86 UEFI Linux manager captured two simultaneous QEMU
targets. The PC99 VM emitted a challenge, expired it and refused admission.
The Arm virt VM reached its management UART. Both remained live during
the comparison. Disconnecting the PC adapter made its capture unavailable.
A second Arm boot appeared on the same surviving collector session and
the same manager boot. Each SSH payload matched its independent QEMU UART
log exactly, with zero skipped bytes reported.

| Run | Arm slot | PC slot | Arm / PC / next Arm bytes |
|---|---:|---:|---|
| [Enrolled image](standard/result.json) | 0 | 1 | 3029 / 9319 / 3029 |
| [Reversed attachment](reverse/result.json) | 1 | 0 | 3029 / 9319 / 3029 |
| [1 GB fitted image](full/result.json) | 0 | 1 | 3029 / 9319 / 3029 |

## Operator procedure

Use the [private enrollment and host pinning procedure](../usb-ssh-fit/).
Keep the manager powered separately. It grants a full root shell to the
operator. The SSH endpoint is the manager. No target login or command
injection is needed for capture. Use non-PTY SSH with the pinned host and
operator keys. Load the two modules once on a fresh boot.

    insmod /etc/usbserial.ko && insmod /etc/ftdi_sio.ko
    for n in 0 1; do cat /sys/class/tty/ttyUSB$n/device/../../serial; done

Independently identify the cables and confirm the expected unique serial
labels. Stop on missing, duplicate or unexpected identity. For the first
row above run these commands on the manager.

    agentos-debug AOS-LAB --collect 0
    agentos-debug PC-LAB --collect 1

On the trusted SSH client keep separate archives. Set MGMT_ADDRESS,
MGMT_PORT, MGMT_KNOWN_HOSTS and MGMT_IDENTITY as for the existing
single-channel client. Use new paths in a private directory.

    umask 077
    MGMT_USB=0:AOS-LAB MGMT_ARCHIVE="$PWD/arm.frame" cargo run --locked --offline -p xtask --bin agentos-console
    MGMT_USB=1:PC-LAB MGMT_ARCHIVE="$PWD/pc.frame" cargo run --locked --offline -p xtask --bin agentos-console

The frame boot_id names a collector session. Use MGMT_PREVIOUS only
within that session. The client refuses cross-session continuation and
leaves no archive on that failure. The reader also refuses a mismatched
serial. Slot 0 shares its writer lock with the legacy single-adapter
command. Each collector retains at most two 1 MiB segments in RAM.
Treat console bytes as untrusted binary data. Recheck cabling and start
a new collection after unplug. A USB serial is a routing check and can be
spoofed. Manager root controls all reports. This test cannot measure
physical UART loss, establish a usable HP console, boot a Pi 5 or prove
admission or isolation on real hardware. The two USB slots are the only
supported selectors.

## Reproduce

Follow the [fitted setup lab](../usb-ssh-fit/) through rotation. Also set
PC99_ADMIT_DISK to the pinned compact PC99 admission raw disk from the
[paired lab](../../dec29/paired-software/). Use a new result path per run.

    unset SSH_RECHECK_FIT AOS_REVERSE_USB
    MGMT_RESULT="$work/standard" make GUEST_OS=none test-installer-dual-console
    AOS_REVERSE_USB=1 MGMT_RESULT="$work/reverse" make GUEST_OS=none test-installer-dual-console
    SSH_RECHECK_FIT=1 MGMT_RESULT="$work/full" make GUEST_OS=none test-installer-dual-console
    cargo test --locked --offline -p xtask --bin agentos-console
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host

Check the actual slot assignments in each receipt. For each run compare
the decompressed a1, p1 and a2 frames after stripping just the first
header line against arm.uart, pc.uart and second.uart respectively.
The [legacy test](legacy/result.json) used a separate compact build with
the same tools. It covered loss, collector death and reattachment.
[Rotation](fit/result.json) exercised three boots including the prior
enrollment. Only the public pins and lab receipts belong in Git.

## Retained failures

The [first compact trial](first/result.json) incorrectly expected a
post-admission marker on a receive-only console. We recorded the actual
refusal and corrected the test before the next trial. The [second
trial](second/result.json) compared the next Arm capture against stale
UART output. The U-Boot read duration differs between the captured
second.uart and a2. Removing the previous scratch log after reaping the
first VM prevents matching its readiness marker. The exact byte check
remains mandatory. Both original failures are retained.

## Media and regression checks

The [fitted writer run](writes/result.json) used the [same image
pin](writes/SHA256SUMS) as the full dual capture. Follow the isolated
direct_lab instructions in the [fitted setup lab](../usb-ssh-fit/) for
`make GUEST_OS=none test-installer-fitted-write`. A private TAP lost
and recovered [carrier](writes/link.json). The 113.767 s run exercised
8,000,000,000 and 16,000,000,000 byte disposable QEMU drives. The Pi
image was checked as data only. Neither image is a resident SSH manager.

The host suite passed with 718 focused tests and 195 ignored. The
management integration binary passed 29 tests with 43 ignored and the
console client passed nine. The explicit QEMU targets above run
separately from those defaults. No kernel or native agentOS code changed.

The separate [compact management regression](normal/result.json)
passed both management and re-enrollment tests using the
[paired inputs](../../dec29/paired-software/) and
`make GUEST_OS=none qualification-management`. All four
[role receipts](normal/roles.json) record uid 0 over SSH.
