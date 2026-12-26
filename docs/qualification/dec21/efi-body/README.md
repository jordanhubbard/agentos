# Full disk body verification, 21 December 2026

[Acceptance](../../acceptance.md#post-flush-uefi-disk-body-verification)
and [commands and media](../../runbook.md#verified-body-before-boot-header).
These are disposable regular-file disks under QEMU TCG. No physical
disk was enrolled, written or booted. The two EFI applications on each
FAT image are identified in loaders.sha256. Extract them with mcopy from
EFI/BOOT, prefixing the local filename with the image name and a hyphen.

The first two lines of versions.txt identify the source parent and
NVMe scratch base. Apply tested.sha256 as the final overlay and
../drain-clock/fixtures.sha256 for host tests. Inventory, sized and
install ran before the additional host counter threshold and C test.
run.sha256 lists their differing files. The EFI source stayed identical.
Verified and fixed repeat sized and install with the counter gate.
Legacy uses the older XD1SPa enrollment from the USB installation
runbook. The original media remain separate. The writer in the new
private bundle is the install run for the current HwWYu0 diagnostics.

Each result preserves cleanup status. The events retain firmware cases,
selected QMP counters, boot markers, readback and comparisons while
excluding local launch paths. The text extracts are firmware messages.
The first read fault after writes in an implicit zero gap must leave
the 4096-byte header intact. Check cut-gap, retry-cut-gap and
unchanged-cut-gap-0 together. The early scan, per-write comparisons,
body scan and firmware probes all contribute to read counters. The
counter threshold is a lower bound and the independent whole-disk
digest remains required.

The fixed run reproduced the install image byte for byte. PC99 USB
read 16,005,173,760 bytes for the 8 GB disk. Pi USB and virtio each
read 32,003,482,112 bytes for the 16 GB disk. USB reported zero backend
flushes on both disks. Virtio reported two. EFI status and these hashes
do not establish persistence after power failure.

PC99 booted on emulated EPYC-Milan-v2 with a 1080p marker and the
survivor IPC diagnostic. The ARM virt U-Boot reader checked 2,828,660
bytes of Pi payload from the new partition without executing that payload.
UEFI installation on AAVMF is a separate test from Pi startup.
