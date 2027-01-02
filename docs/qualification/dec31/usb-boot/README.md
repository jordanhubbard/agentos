# Boot the diagnostic installer from x86 UEFI USB

For new builds, [verify and test the exact capacities](../usb-capacity/)
using the provisioning dependencies as well as the boot tools below.

For current builds also see the [wired network prerequisites and
offline rules](../usb-realtek/). The original captures below predate
the addition of the HP Ethernet driver.

[Acceptance](criteria.txt) · [Trust boundary](../../../TCB.md) ·
[Archive checks and writer constraints](../usb-full/) ·
[Physical gate](https://github.com/jordanhubbard/agentos/issues/468)

Use a dedicated x86-64 management environment. This private image boots
a Linux text menu and carries **both** board archives. It prepares a
separate removable disk. The PC and Pi outputs contain the original
diagnostic payloads. They lack a resident installer, cluster services
and SSH credentials. Keep independent runtime management available
through the [existing procedure](../usb-ssh/). The Pi cannot boot this
x86 installer. Prepare its card on the x86 machine in a USB reader.

## Build and repeat without touching hardware

Follow [the full archive setup](../usb-full/) through exporting the
absolute BOOT_DISKS, BOOT_RECEIPT, MGMT_DEPS and USB_MODULE paths.
Use an isolated trusted Linux build account, matching kernel modules in
/lib/modules, KVM, QEMU, Ubuntu OVMF, jq, cpio, zstd, libzstd and OpenSSL
development files, grub-mkstandalone with x86_64-efi modules, sgdisk,
mkfs.fat and mtools. The test exercises the 8000000000-byte PC and
16000000000-byte Pi pair. Use a new private directory for every build.

    umask 077
    work=$(mktemp -d)
    export MGMT_RESULT="$work/test"
    export INSTALLER_PRIVATE_EXPORT="$work/private"
    make GUEST_OS=none test-installer-usb
    export INSTALLER_OUT="$INSTALLER_PRIVATE_EXPORT"
    (cd "$INSTALLER_OUT" && sha256sum -c SHA256SUMS)
    MGMT_RESULT="$work/display" make GUEST_OS=none test-installer-console

Require the Make exits, both result.json files and inspection of menu.png
and selection.png. The first test generates new operator and host keys.
Omitting INSTALLER_PRIVATE_EXPORT discards the temporary image and keys.
If exported, protect the entire directory, including operator and
installer.raw, as root credentials. Keep the operator key off the USB.
Check the image hash through an independently trusted record. These
local checksums do not authenticate downloaded images. For a personal
operator key, build separately with a new absolute output path and
MGMT_PUB pointing at a single trusted Ed25519 public key.

    MGMT_PUB="$HOME/.ssh/id_ed25519.pub" INSTALLER_OUT="$work/personal" make GUEST_OS=none installer-usb

This separate build has fresh identity and requires its own qualification.
No command here provisions a physical disk.

## Operation and recovery

OVMF loads the fallback EFI executable from GPT/FAT. GRUB loads the kernel
and initramfs from its embedded disk. Linux loads the pinned USB storage,
HID and e1000 modules. The private SSH service requests 10.0.2.15/24 on
eth0 without a gateway. Reserve this address on a dedicated network.
Never boot this image connected to a shared LAN. The local menu needs
no network. For a private direct connection, pin host.pub out of band
and use the corresponding operator key. Example from the export directory

    printf '10.0.2.15 %s\n' "$(cat host.pub)" >known_hosts
    ssh -F /dev/null -o StrictHostKeyChecking=yes -o UserKnownHostsFile="$PWD/known_hosts" -o IdentitiesOnly=yes -i operator -t root@10.0.2.15

Run agentos-install in that full administrative shell. Use logread for
the volatile SSH log. Select 1 for PC or 2 for Pi. Review capacity and
enter a whole removable target path. Check the displayed USB serial and
raw digest against the approved inventory. Empty input cancels. Use p
from the local board menu to power off after all writes have finished.
A local selection and SSH writer share a nonblocking lock during execution.

No physical operation has been approved. Before any write, including
creating the installer stick, obtain authorization for the exact device
and command, data loss, backup and restoration plan described in the
[writer instructions](../../../../tools/media-writer/). Keep known-good
boot media. Quarantine interrupted targets and do not retry in place.
Power off to stop SSH. Replace the whole preparation image and both keys
to revoke access. A copied older image remains usable with its old key.
Do not distribute private images. GRUB, Linux, BusyBox, Dropbear and
linked libraries need separate redistribution and source review.

## Evidence

[Versions](versions) and [provision receipt](provision.json) identify the
inputs. A first firmware experiment failed with the split CODE file used
as a standalone BIOS. [Failure](initial-bios.log) retained. The combined
OVMF.fd [loaded USB](initial-serial.gz). The initial interactive run
showed Dropbear messages over the prompt. The tested image directs them
to a bounded volatile syslog buffer.

[First campaign](first/) ran 111.15 s with identical simulated serials
and SSH poweroff. [Second](second/) ran 112.29 s with distinct serials,
local poweroff and opt-in private export after the checks. The latter
observed a local menu via the pinned SSH connection 7.035 s after VM
launch. QEMU used q35, KVM host CPU, 1536 MiB, xHCI, USB keyboard,
read-only setup stick, e1000 and restricted loopback forwarding. No
kernel or initrd was injected by QEMU. Controller input selected PC and
cancelled at the path prompt. A wrong SSH key failed and the authorized
key obtained root. SSH PTY cancellation at the serial prompt left all
8 GB zero. The two successful menu operations copied the selected payloads
to separate fresh file-backed USB disks. After shutdown the host checked
both raw hashes against the supplied receipt. No disk execution is claimed
from this campaign. The [preceding lab](../usb-full/) exercised cold boot
and PC runtime with the same payload identities. The logs.tar.gz archives
contain terminal data and authentication logs. No private key or boot
image is in the repository.

[Build rejection](reject.gz) used a private Pi archive truncated to 1024
bytes. [Output reuse](existing.gz) was refused with existing image and
host pin intact. Both Make calls returned 2 as expected. [Host](host.gz)
passed including 717 xtask tests (195 ignored). The [management tests](unit.gz)
passed 15 active (17 ignored). The firmware test is explicitly invoked
separately. This is a hosted service image change with no new seL4 OS
assurance claim.

The [second image without a NIC](display/) displayed an ifconfig error
and an empty candidate list. The final build explicitly handles offline
mode, requires the entered disk to be one of the listed names and
explains how to rescan. On the same boot stick bytes in a separate QEMU
with no NIC, serial or target disks, I reviewed the [local menu](offline/menu.png)
and [Pi selection](offline/selection.png). They show offline operation,
both choices and the 16 GB no-drive message. Pressing Enter returned to
selection and p powered off. The display harness requires screen review
because it checks capture and exit, not text. The final [test-host](host-final.gz)
also passed.

Two additional PTY probes in the final networked VM ran alongside the
normal harness. With the same pinned operator connection, run
/bin/agentos-install with SSH -tt. Select 1 then /dev/sda to exercise
[unlisted target refusal](unlisted.gz). During another menu write select
2 then /dev/sdc to exercise [busy refusal](busy.gz). Both returned 1
before confirmation. These path names apply only to this synthetic
topology. The advisory lock lasts through writer exec. It does not
restrict a root shell running other commands.

The FAT formatter reports 130048 available KiB and a smaller requested
129024 KiB. The latter is the 258048-sector ESP from LBA 2048 through
260095. Formatting the rest of the disk would overwrite the backup GPT.
The private build uses Ubuntu GRUB 2.14 (GPL-3+), Linux and BusyBox
(GPL-2 family), Dropbear (MIT plus component notices) and libzstd
(BSD-3-Clause or GPL-2). See the source package copyright records and
the extracted dropbear-bin copyright file. This inventory is partial.

The [final firmware run](final/) passed in 107.78 s including both
disk checks after local poweroff. Its image digest matches the
[disconnected test](offline/SHA256SUMS) and the private export. The
disconnected run used a separate read-only copy of that image while
the networked run was in progress.
