# ARM diagnostic audit and desktop kit 5we5mi

[Criteria](../../acceptance.md#arm-diagnostic-audit-authority) ·
[Authority model](../../arm-checkpoint.md#diagnostic-audit-reader) ·
[Commands](../../runbook.md#arm-audit-kit-5we5mi)

## Build provenance

The last two entries in versions.txt are the parent checkout and the
NVMe build base. The 107 files in timing.sha256 were overlaid and
verified on the latter for the final timing run. Earlier builds omit
boards/rpi5/cost.c and xtask/src/qualification/arm/cost.rs and replace
the indicated hashes with the corresponding delta. The SDK and U-Boot
inputs are pinned in boards/rpi5/inputs.sha256. The offline bundle
retains configs, compiled input hashes, SDK and firmware licenses.
The debug Microkit 2.3.1 boards are qemu_virt_aarch64 (one Cortex-A57,
2 GiB, TCG) and rpi5b_2gb. The native agentOS loader pair is a
separate boot. No change to the kernel proof boundary is claimed.

## Evidence ledger

* oldpin — the original checker rejected the new Pi files (pre-pin.json).
  Compare independent offline builds of pi.raw, virtboot/u-boot.bin and
  the virt Microkit image with the qualification outputs using cmp.
  The board payload also matched the standalone rpi5b_2gb build.
* pins — arm.json and markers.txt cover real seL4 calls, the loss
  boundary, stopped worker, successor access and five adverse QEMU
  compositions. arm.jsonl omits launch commands and host identifiers.
  The SD control ran U-Boot 2024.07 on raspi4b and refused the Pi 5
  image. The unit suite initially failed the SD transcript test because
  it embedded the previous payload length (334 passed, one failed,
  one ignored). The test now derives the length and corrupts it for
  the negative case. pair.json covers the additional PC99 service
  test with visible 1080p output and a serial-free USB rehearsal.
* sd — the corrected unit test, legacy HwWYu0 rehearsal, separate
  inventory and smaller installer (sized.json) passed. The inventory
  image matched the previous readback kit byte for byte.
* tested — the UEFI allowlist adds only the retained manifest digest.
  mixed.json rejects the previous reader paired with the new Pi FAT
  even with recalculated manifest sums and matching caller pin.
  raw.json covers standalone export. efi/ includes filtered fault
  events and firmware excerpts. The full writer checked 8 GB PC99 and
  16 GB Pi files, including Pi USB. Body and header failures, uncertain
  readback and quarantine remain distinct. The Pi check reads and
  validates the payload without executing it.
* timing — measure.jsonl contains QMP shutdown and host measurements.
  The diagnostic virt image, Pi disk and reader still matched the
  independent rebuild. The benchmark is compiled separately with
  the cost target and never copied to the FAT. One exploratory
  CNTVCT_EL0 read reached the observer's unexpected fault path.
  No timer access was added. The timing worker performs three samples
  to suspend the spinner and then 24 batches of 20,000 SWAP calls.
  Off invokes service directly inside the observer's protected call
  handler. On takes the normal dispatch and recording path. Each pair
  reverses the previous order. The observer checks exact trace advances
  and the worker checks each value. The collector is idle in this
  variant. This measures incremental dispatch and recording together.
  One batch includes one completion call, serial output, host polling
  (1 ms sleep), emulator scheduling and other host activity.

Paths in public result excerpts are shortened to basenames. Private
logs and full receipts are under the retained kit's receipts directory.
The kit has no production VMM or cluster service. There is no evidence
of HP firmware boot, Pi firmware execution, USB serial support,
Ryzen guest virtualization, DMA safety or physical persistence here.

## Timing interpretation

The two independently built cost.img files compared equal. The Pi
cost target refused before creating an output directory. The median
paired difference in host time per call was −543 ns in measure.jsonl
and +609 ns in repeat-cost.jsonl. Across 24 pairs the median was +22 ns
and the range was −3,362 to +11,321 ns. This run cannot resolve the
incremental cost reliably. It supplies no hardware bound or evidence
that recording accelerates the service. Use a separately authorized
clock source on the target for a latency contract.

## Regression and reproduction details

Run cargo test --offline -p xtask, make test-host policy-check and
make qualification-desktop-write. The latter explicitly ran the SATA
case skipped by default. units.txt includes the initial SD failure.
The source overlay for these final checks is timing.sha256.
Desktop media use AOS_PC99_DISPLAY=1080p and AOS_PC99_IPC=survive.
To reproduce the mixed failure copy the retained boot-kit directory
to private scratch, replace virtboot.bin with the HwWYu0 copy and
regenerate SHA256SUMS with sha256sum over agentos-pc99.raw.zst,
agentos-pi5b.raw.zst, provision.json and virtboot.bin in that order.
Use the new checksum of SHA256SUMS for BOOT_KIT_SHA256 and the scratch
directory for BOOT_KIT with make qualification-rehearse. Expect
“unqualified Pi FAT and reader combination” before any export.

The retained pc99.raw and pi5b.raw were reread after copying. Both
hashes equal the corresponding firmware installations, including the
second Pi installation via USB. The archive passed SHA-256 verification.
The tar metadata comparison reported differing modification times.
Extraction to private scratch and recursive byte comparison of the
kit files passed. The writer and inventory compressed streams were
decompressed and compared to the raw images before retention.

make gate passed on the oldpin overlay with 45 board pass markers
(25 AArch64, 10 RISC-V, 10 x86-64) including two-guest VNET routing.
See gate.txt for the markers. This was before the updated Pi pin,
SD fixture, firmware allowlist and timing control. The final source
was tested separately with the host suites and ARM qualification.
No second full gate run is implied.

repeat.json records a second paired build and QEMU rehearsal with the
timing overlay in 207.176 seconds. The new kit identity was used only
for this rehearsal. The retained writer and raw exports use 5we5mi.
