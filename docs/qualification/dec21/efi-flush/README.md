# Firmware flush fault qualification, 21 December 2026

See [acceptance](../../acceptance.md#uefi-flush-failures-at-both-commit-boundaries)
and [reproduction](../../runbook.md#firmware-flush-faults). All writable
targets were disposable host files. QEMU TCG presented virtio-blk to
OVMF on Q35 EPYC-Milan-v2 and to AAVMF on ARM virt Cortex-A57. The
installer itself booted from USB. Separate success cases wrote via USB.
The host and firmware are trusted. No real machine was provisioned.

## Where the failure occurs

The [blkdebug rules](https://www.qemu.org/docs/master/devel/testing/blkdebug.html)
in [efi.rs](../../../../xtask/src/qualification/provision/efi.rs)
arm on the first write. State 2 faults the first flush. State 3 faults
the next flush. State 4 faults the first subsequent read, which is
the header check. Each fault occurs once. Every retry runs a fresh
firmware instance on the same disk without injection.

|Virtio case|Completed flushes|Failed flushes|Failed reads|Visible state and retry|
|---|---:|---:|---:|---|
|flush-body, arm-flush-body|0|1|0|Original enrollment, nonempty disk refused|
|pc-flush-header, flush-header|1|1|0|All bytes visible, no enrollment|
|read-final on PC|2|0|1|All bytes visible, no enrollment|

An observed whole-disk match in the last two rows cannot override the
uncertain result. The host sees cached bytes even after a failed flush.
For every retry check t0 write counters and the unchanged comparison.
The header write is not atomic. Preserve the original and use a fresh
private image to recover. These tests inject I/O errors, not power loss.

## USB investigation

In Ubuntu edk2 2025.11-3ubuntu7.4 the OVMF X64 and ArmVirt firmware
descriptions include UsbMassStorageDxe. Its
[flush method](https://github.com/tianocore/edk2/blob/edk2-stable202511/MdeModulePkg/Bus/Usb/UsbMassStorageDxe/UsbMassImpl.c#L298-L324)
immediately returns EFI_SUCCESS. That matches the observed zero USB
backend flushes. The QMP virtio counters validate error propagation on
a separate device path. Neither path qualifies the HP USB controller,
Pi SD controller, a disk cache or a USB bridge.

The source inspection used Ubuntu's signed resolute-updates InRelease
and SHA256-checked main/source/Sources.xz, followed by all three source
package hashes. The original signed index may age out. Obtain those
files from the [Ubuntu source archive](https://archive.ubuntu.com/ubuntu/pool/main/e/edk2/)
or a corresponding snapshot. Verify edk-source.sha256 before extraction
with dpkg-source into unpack. The inspected paths in edk-check.sha256
include UsbMassImpl.c lines 318–324, OvmfPkgX64.fdf line 304 and
ArmVirtQemuFvMain.fdf.inc line 180. This is package source inspection
and runtime observation. No firmware rebuild equivalence is claimed.

## Build and evidence map

versions.txt gives the repository parent and the isolated NVMe build
base followed by tools. The tested overlay and ../drain-clock/fixtures.sha256
identify the final sources and additional host fixtures. Other source
manifests list substitutions against tested.sha256. The compile overlay
failed before boot because the first tuple inferred a String reference
instead of a string slice. Use pc.as_str() to establish the slice type.

|Overlay|Runs|What changed|
|---|---|---|
|run|sized, fixed|Body flush on PC and header flush on ARM|
|matrix|all, current|Both flush boundaries on each architecture|
|message|short, release|Read header after flush and qualify success message|
|tested|header, complete, inv|Inject final read failure and repeat inventory|

The first name of each pair uses the small geometry with partial final
pages. The second uses the retained 8 GB PC and 16 GB Pi layout.
The earlier firmware success messages in run and matrix are historical.
Use only the latest tested writer for this rehearsal. The events are
reduced to firmware observations, selected counters, retry comparisons,
host boot and readback. Private commands and paths are omitted.
firmware.txt contains console extracts. Loader digests can be checked
with mcopy from EFI/BOOT in each image using the local filenames from
loaders.sha256. The inventory executable has no disk writer.

All nine QEMU runs passed with no remaining children and successful
scratch cleanup. The final full run took 274.371 seconds and reproduced
the release installer byte for byte. The packaged disk digest is in
media.sha256. Both final geometries showed matching full disk hashes
after each late failure, zero writes on all five fault retries and the
expected QMP fault counts. This remains a diagnostic installation test.
