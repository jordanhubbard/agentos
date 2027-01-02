# Capture a target console through the private installer

For longer sessions see [detached collection and restart](../usb-monitor/).

[Criteria](criteria.txt) · [Trust boundary](../../../TCB.md) ·
[Reader](../../../../tools/management/debug.c) ·
[Integration test](../../../../xtask/tests/management/usb_boot.rs) ·
[Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The x86 UEFI USB can stay on a dedicated Linux management station while
a separate target boots. The station accepts the enrolled root key.
No SSH key or agent is added to the target. This consumes a separate
station if both target machines are to run simultaneously.

For the isolated lab, use the [pinned SSH procedure](../usb-boot/).
In that administrative shell load the optional modules once per boot.

    insmod /etc/usbserial.ko && insmod /etc/ftdi_sio.ko

Run the following remote command through the same pinned SSH connection
with -T. Redirect stdout **on the client** to a new private file with
umask 077. Never stream console bytes to a terminal. Keep stderr separate.

    agentos-debug AOS-LAB

AOS-LAB is the QEMU serial number. Only ttyUSB0 with USB identity
0403:6001 and the supplied serial is accepted. The reader opens once
for input, sets raw 115200 8N1, flushes stale input and sends READY
on stderr. Start the target then. The window lasts five seconds with
a 1 MiB ceiling and a 12 second process alarm. Discard partial output
on any error. Repeating the command creates a fresh window with a gap.
A successful read alone cannot establish boot, continuity or authenticity.
There is no replay, background spool, terminal emulation or remote input.

Opening a tty can assert modem lines and a tty can echo before raw mode.
Any future physical setup needs independent electrical review and an
RX-only path with no transmit, flow control, power or reset connection
back to the target. No wiring, flashing or physical installation tested.
No HP console, Pi UART, persistent target SSH or two-node hardware claim.

## Reproduce

Use the [capacity procedure](../usb-capacity/) through BOOT_RECEIPT and
BOOT_DISKS. Use the [compact manager inputs](../usb-pair/) with MGMT_ARM
pointing to pair/arm, MGMT_PROFILE=compact and the pinned module files in
/lib/modules/7.0.0-48-generic. Use fresh private output paths.

    work=$(mktemp -d)
    MGMT_RESULT="$work/debug" make GUEST_OS=none test-installer-debug
    cmp "$work/debug/capture" "$work/debug/uart"
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host

## Results

The initial [launch](first/result.json) and [driver probe](probe/result.json)
failed because the QEMU serial adapter was absent before the target
connected. Setting always-plugged=on exposed the adapter independently.
The [small disks](plug/result.json) passed. SSH rejected a different serial,
silence and mid-session unplug. The 3,029 captured bytes matched the
independent Arm virt UART log including both admission and management
readiness messages. The target used the pinned Arm admission disk and
TCG. The x86 manager used KVM. SSH still served root and the menu verified
both disposable writes after unplug. The host suite passed with 718 active
xtask tests and 195 ignored. The management binary passed 18 active tests
and ignored 23, with the gateway explicitly executed separately.

The [full-size run](full/result.json) repeated the gateway checks with
8,000,000,000 and 16,000,000,000 byte disks and a fresh private export.
It passed in 152.81 s with another byte-exact 3,029 byte capture.
[Extract the logs](full/logs.tar.gz) in a private directory and compare
capture with uart. The two disks contain diagnostics. The captured Arm
boot came from a third, independent Arm virt disk. No private enrollment
or bootable image is distributed here.
