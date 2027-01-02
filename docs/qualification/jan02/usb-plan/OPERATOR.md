# Inventory three removable USB disks for the build menu

Use a trusted x86-64 Linux preparation host with procfs, sysfs, libgcc,
libcrypto.so.3 and permission to read the named whole disks. Keep
automount disabled and other writers away. These two programs have no
disk-writing mode. Inspect only the three explicitly authorized devices.
No physical operation has been approved in the QEMU rehearsal.

Keep agentos-media-plan and agentos-readback together in a trusted
directory with protected parents. The planner launches the sibling
readback program. Authenticate the SHA256SUMS file against a separate
trusted record first. A checksum beside an untrusted binary is insufficient.
Do not use setuid. Check the actual serial markings and which card is
in each adapter before assigning roles.

For the three authorized whole-disk paths, set PC_DEVICE to the HP
target, PI_DEVICE to the Pi target and SETUP_DEVICE to the separate
x86-64 UEFI installer drive. A supported path is /dev/sdX with X replaced
by one lowercase letter. Run from the trusted directory.

```sh
set -eu
umask 077
sha256sum --strict -c SHA256SUMS
work=$(mktemp -d)
./agentos-media-plan "$PC_DEVICE" "$PI_DEVICE" "$SETUP_DEVICE" >"$work/inventory.json"
cat "$work/inventory.json"
```

Require exit zero. Review path, serial, sequence and byte count in each
entry. All three disks must have different serials and sequences. A card
reader can retain its serial across card changes. Two matching scans
cannot establish continuous attachment or detect every swap. The check
does not inspect contents, mounts or holders. It cannot establish that
the disks are blank, safe to write or compatible with target firmware.

On the build host, run `make GUEST_OS=none install-media` with the
documented menu prerequisites. For choices 3, 4 or 5 enter the decimal
bytes in this order.

1. pc99.bytes for the HP
2. pi5b.bytes for the Pi 5B
3. setup.bytes for the installer drive

Review the menu before confirming file creation. This procedure never
sends a build confirmation. Choice 5 grants unauthenticated Pi UART
control. Keep that connector physically isolated. Keep all SSH setup
images private. On any disconnect, identity discrepancy or card change,
discard the inventory and begin again. Physical writing requires separate
authorization for the exact command, impact, backup and recovery plan.
