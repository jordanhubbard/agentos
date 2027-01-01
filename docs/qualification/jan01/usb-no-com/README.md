# USB setup and PC boot without a COM port

[Criteria](criteria.txt) · [Installer harness](../../../../xtask/tests/management/usb_boot.rs) ·
[PC boot](../../../../xtask/tests/management/display.rs) · [Physical scope](https://github.com/jordanhubbard/agentos/issues/468)

## Console boundary

The Linux installer can be reached over SSH after its network and
Dropbear start. The local keyboard and virtual terminal are independent
of UART input. Before Linux starts, network access to this manager cannot
show firmware errors. Once the installer powers down, its SSH endpoint
goes away. A PC booting the diagnostic disk needs an independent display
or capture device. The QEMU test harness alone controls QMP. The installer
and target receive no QMP access.

This setup exercises two distinct PC configurations. The installer uses
q35 KVM with the host CPU, e1000 on an isolated TAP, USB keyboard and
xHCI. The installed PC uses q35 TCG, EPYC-Milan-v2, fresh OVMF variables,
1920×1080 VGA, xHCI and no NIC. Both use -serial none. Neither emulates
the HP motherboard or validates its Realtek hardware. Loading a driver
does not demonstrate a working physical NIC. No physical USB drive,
network link or machine is involved.

## Repeat

Follow [fitted SSH setup](../usb-ssh-fit/) including the exact
[isolated direct_lab function](../../dec31/usb-direct/) and trusted
target pins. Retain the private installer, operator key and host pin
outside the repository. Keep the standard 8 GB PC and 16 GB Pi sizes.
Use a new result path. The command writes only disposable QEMU disks.

    MGMT_RESULT="$work/no-com" direct_lab PC99_SHA256="$PC99_SHA256" \
        PI5B_SHA256="$PI5B_SHA256" SSH_SETUP_RAW="$SSH_SETUP_RAW" \
        SSH_SETUP_SHA256="$SSH_SETUP_SHA256" SETUP_BYTES="$SETUP_BYTES" \
        make GUEST_OS=none test-installer-no-com

The normal serial path still requires its firmware marker. For this
separate scenario Linux must report all 32 pinned kernel slots as
uart:unknown, including the legacy I/O address at 0x3f8. The guest must
identify sda as read-only and report AOS-SETUP through that disk's USB
ancestor. These are lab checks. Never infer physical drive identity from
Linux enumeration order. The installer must still survive network loss,
reject an incorrect SSH identity, allow keyboard cancellation, reject a
pasted confirmation, leave the PC drive zeroed after cancellation and
verify both written disks. The host independently hashes all target bytes
and checks the setup disk pin.

Run the [opposite control](control/result.json) on loopback with COM1
present and no writable disks.

    MGMT_RESULT="$work/control" make GUEST_OS=none test-installer-com-control
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host

The control used the same fitted image. It required the firmware serial
record, observed a 16550A on slot zero and rejected the no-COM assertion
for precisely that reason. The management tests also reject missing,
truncated, reordered and active UART input. The management binary passed
30 default tests with 45 ignored. The host suite passed with 718 focused
tests and 195 ignored. The [separate dual collector run](dual/result.json)
exercised the existing serial-enabled manager helper.

## Results

The [first run](first/result.json) reached the menu over SSH at 5.113 s
and completed in 116.483 s. It checked the USB serial list and read-only
flag separately, without booting the output. The second run checks the
serial at the USB ancestor of sda and adds a cold boot. Installer time
includes SSH polling and the host's operations. These figures are
observations on a shared emulator host.

The [complete run](second/result.json) reached the menu at 5.095 s and
finished in 129.968 s. The [installed PC](second/usb-runtime.launch)
used the same open file identity checked before and after its boot, with
read-only USB attachment. The [first matching QMP frame](second/display.json)
arrived 6.260 s after starting the PC timer, including firmware and polling.
It showed all 64 alternating eight-pixel green and white bars across the
top 16 rows as specified by the [PC99 runbook](../../runbook.md). Only
these 8,192 pixels are a diagnostic signal. The full frame digest differs
from the earlier IDE display trial. The remaining pixels are outside the
check. A static pattern cannot demonstrate continued execution or
workload progress. The test reaps the PC after capture. No Pi was booted.

From this directory, independently replay the stored image and compare
the disk pin and frame digest with the receipts.

    set -eu
    scratch=$(mktemp -d)
    gzip -dc second/pc.ppm.gz >"$scratch/frame"
    echo "$(jq -er .frame_sha256 second/display.json)  $scratch/frame" | sha256sum -c -
    test "$(jq -er .pc_sha256 second/display.json)" = "$(jq -er .disks.pc99.sha256 second/result.json)"
    rustc --edition 2021 check.rs -o "$scratch/check"
    "$scratch/check" "$scratch/frame"

The negative control was added after launching the complete run. It
adds a separate ignored test and Make entry only. No installed binary
or kernel changed. The [private setup image](../usb-two-tty/) remains
outside Git. The PC and Pi images are diagnostic media only.
