# Prepare the HP wired installer path

[Acceptance](criteria.txt) · [Trust model](../../../TCB.md) ·
[HP inventory](../../followup.md) · [Physical gate](https://github.com/jordanhubbard/agentos/issues/468)

The private x86 USB installer previously loaded only e1000 for Ethernet.
The HP reports PCI 10ec:8168. Linux 7.0.0-48-generic declares an
[r8169 match](alias) and [two dependencies](deps). The service image
now includes those modules and all 28 firmware files requested by
that build. The decompressed firmware hashes are checked in the staged
tree and independently from the running installer over pinned SSH.
The image carries the Realtek copyright and permission notice from
Ubuntu linux-firmware-realtek in /lib/firmware/LICENCE.r8169.

**Keep the installer on a dedicated management cable or isolated switch.**
The local console requires no network. At startup the menu requests SSH
on 10.0.2.15/24 only after successful driver loads and a single visible
non-loopback interface named eth0 with the HP or QEMU 8086:100e ID.
Other interfaces or driver errors leave SSH disabled. Disconnecting
a cable does not remove a device. Reboot with the intended topology.
There is no automatic selection after hotplug. Device discovery,
address assignment and a working link are separate checks. Never use
the private export on a shared LAN. Protect its operator key and the
image containing its host key.

The changes affect Linux management media only. The two target disks
still contain diagnostic payloads. Neither has resident SSH. This work
does not qualify HP Ethernet, a seL4 driver, NIC handoff, DMA isolation,
the Pi or an installed physical cluster. Validate actual PHY revision,
firmware requests, negotiated link, local console, pinned debug access
and recovery on approved hardware before relying on this path.

## Repeat on a development host

Use the [USB boot setup](../usb-boot/) with the matching Ubuntu module
tree and compressed files under /lib/firmware/rtl_nic. Compare modinfo
and modprobe output with the manifests after any kernel change.
Use [pair inputs](../usb-pair/) for the last command only. Never attach
host devices to these tests.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    work=$(mktemp -d)
    export INSTALLER_PRIVATE_EXPORT="$work/private"
    MGMT_RESULT="$work/final" make GUEST_OS=none test-installer-usb
    export INSTALLER_OUT="$INSTALLER_PRIVATE_EXPORT"
    unset INSTALLER_PRIVATE_EXPORT
    (cd "$INSTALLER_OUT" && sha256sum -c SHA256SUMS)
    MGMT_RESULT="$work/none" make GUEST_OS=none test-installer-console
    MGMT_RESULT="$work/multi" make GUEST_OS=none test-installer-multiple-nics
    MGMT_RESULT="$work/other" make GUEST_OS=none test-installer-multiple-nics 'INSTALLER_TWO_NICS=-nic user,restrict=on,model=e1000-82545em'
    unset INSTALLER_OUT
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host
    MGMT_RESULT="$work/installed" make GUEST_OS=none test-usb-placement

Inspect both screens in each display case. Require offline mode, the
board menu and the Pi capacity message after keyboard selection. The
two-adapter case must also explain ambiguity. The display runner checks
boot-stick integrity, image capture and poweroff. It does not parse
pixels or perform an independent port scan.

## Observations

The [final UEFI run](final/result.json) reached a pinned SSH menu in
7.034 s and completed in 110.648 s. It rejected a wrong key, checked
cancellation against a blank file, wrote both 8 GB and 16 GB virtual
USB disks and checked the hashes again from the host. The [image](final/SHA256SUMS)
matched the separately booted copies with [zero](none/menu.png),
[two](multi/menu.png) and [alternate](other/menu.png) adapters.
All three displayed offline mode. The two-port warning was visible.
Each Pi selection showed 16000000000 bytes and no matching disk.
The alternate model checks observed behavior only. The only working
link exercised here was QEMU e1000. No test fetched firmware through a
physical NIC.

The first [build](diag.gz) lacked mmd on PATH. With mtools 4.0.49 the
[initial run](full/result.json) passed in 112.583 s, with display runs
zero, two and unsupported. The final run adds the firmware notice in
the initrd and checks it from the guest. In separate disposable copies
of tools/management beside tools/media-writer, replacing a hash with
64 zeros for [r8169](r8169.gz), [HID](modules.gz) and [one firmware](firmware.gz)
each stopped the image recipe before initrd creation. Use the usb-menu
stage, new MGMT_OUT, test MGMT_PUB and the same dependencies to repeat.
Final [host tests](host2.gz) passed including 717 xtask tests with 195
ignored, [management](unit2.gz) 16 passed with 20 ignored, formatting
passed. Each logs.tar.gz contains harness output, including terminal
control sequences. Keys and boot images are excluded.

The separate QEMU admission workflow **failed twice**, [before](pair/)
and [after](installed/) adding the notice. Both reached placement and
reconciliation. The terminal fault injection timed out STATUS 14 on the
stopped Arm target, [refused retry](installed/control-loss.json) and
then [collected zero of 39 bytes](installed/late-read.json) on the
independent reader. No cause follows from the zero count. These failures
remain outside the successful diagnostic media result.
