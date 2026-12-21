# SD controller verification of the exported Pi disk

[Acceptance](../../acceptance.md#sd-controller-check-before-raw-pair-publication)
and [archive rehearsal](../../runbook.md#hp-and-pi-sd-export-from-the-private-archive).
Linux x86-64 NVMe scratch builds used the two source overlays and
[versions](versions.txt), with source parent and scratch checkout
base last. The [manifest](../arm-pressure/kit.sha256) is independent
of the transport. Kit jDGMGk contains the current pinned FAT partitions.

## Scope

The [new mode](../../../../xtask/src/qualification/provision/kit.rs)
retains the existing GPT, FAT, AMD QEMU display, sentinel storage and
virt firmware readback checks. It also extracts and pins the exact Pi
loader from the verified full disk. QEMU's raspi4b board requires a
power-of-two capacity. A private 17179869184-byte qcow2 overlay uses
the original 16000000000-byte raw file as its backing. No partition
or raw disk resizing is performed. QEMU runs with snapshot writes.
A second whole-file hash must match before publishing the pair.

The independent [SD checks](../../../../xtask/src/qualification/arm/sd.rs)
verify the actual current payload extent at byte 1840128 against the
pinned SHA-256. They require reads of the MBR, FAT boot sector and
all 5555 payload sectors. Unexpected commands, writes, erase events,
unknown records and out-of-range reads fail the test. The extent
belongs to this pinned FAT. A new layout needs independent review.
U-Boot must independently report the full length and hash success,
refuse the wrong board and stop at its prompt before QMP shutdown.

This uses the Pi 4B device tree built from the same U-Boot source
as the loader. It bypasses VideoCore and config.txt. The Pi 5B board
path, hardware UART, HP display and USB console are unqualified.
These disks contain separate diagnostic programs. There is no cluster
service or guest migration on the media.

## Observations

[Initial export](first-export.json) and [initial ARM](first-arm.json)
failed because [generic blockstats](first-counters.json) reported zero
reads despite a successful load. A manual QMP probe also reached its
26-second timeout and provided no block evidence. A separate bounded
trace probe exposed SD-specific block events. The updated harness
uses these for actual sector coverage while retaining generic write
and discard checks. The desktop still requires positive QMP reads.
[Trace excerpts](trace-excerpts.txt) are from the first passing export.
Full traces, serial and QMP replies remain in each local run directory.

[ARM regression](final-arm.json) rebuilt the two profiles, checked
native and virt boots, worker turnover and four SD refusals. Its
raspi4b.dtb was byte-identical to the standalone dtbs build from
the retained 5we5mi U-Boot configuration. Run make qualification-arm
with the [offline inputs](../../runbook.md#arm-audit-kit-5we5mi).
[Host checks](checks.txt) used cargo test --offline -p xtask and
make test-host policy-check qualification-desktop-write. No board
code changed and the full OS gate was not repeated.

The [missing pin](final-nopin.json) and [altered DTB](final-bad.json)
failed before QEMU launch and left no raw pair. Reproduce by unsetting
BOOT_KIT_SHA256 or changing byte one in a disposable DTB copy.
[Legacy raw export](final-legacy.json) remained functional.

[First passing export](final-export.json) took 55.685 s and
[archive replay](final-archive.json) took 49.858 s. Both traces recorded
2859520 SD read bytes. The only differences were the card address
arguments for CMD09 and CMD07. Both produced identical raw hashes.
The [independent readback](readback.txt) used disks.sha256 after the
second publication. Both guardian reports recorded no remaining
children and scratch removal.

The retained private archive was assembled from the five files in the
jDGMGk boot-kit directory, USAGE.txt, repository LICENSE, the retained
firmware LICENCE.broadcom, U-Boot 2024.07 Licenses as U-Boot-Licenses
and raspi4b.dtb from the ARM regression. With those entries staged
under a private directory named pack, use GNU tar from its parent.

```sh
tar --sort=name --mtime=@1720396800 --owner=0 --group=0 --numeric-owner \
  --mode='u+rwX,go-rwx' -cf agentos-hp-pi5b-diagnostics.tar -C pack .
```

The [archive checksum](archive.sha256) refers to this specific local
bundle. It includes no writer. It is not cleared for redistribution.
