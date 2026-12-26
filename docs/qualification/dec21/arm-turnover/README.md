# ARM diagnostic turnover and desktop kit HwWYu0, 21 December 2026

[Acceptance](../../acceptance.md#arm-diagnostic-worker-turnover) ·
[Protocol](../../arm-checkpoint.md#supervised-fault-probes) ·
[Reproduction](../../runbook.md#arm-worker-turnover-kit-hwwyu0)

The final two lines of versions.txt identify the parent checkout and the
local build base, in that order. For the NVMe builds the 99 files in
writer.sha256 were overlaid on that base and verified. Each of the
following manifests lists only the substitutions relative to that set.
The C diagnostic, composition and build rule are identical across sets.

|Overlay|Runs in results.jsonl|
|---|---|
|inputs.sha256|arm and kit refused the changed Pi files under the old pins. The separate OS gate also used this overlay.|
|final.sha256|arm2 and kit2 passed after independent SDK rebuild and pin update.|
|verified.sha256|legacy and mixed checked the paired pins after adding source and reader checks.|
|writer.sha256 unchanged|raw, uefi, sized, inventory, arm3 and older-efi, after admitting the reviewed manifest for the fixed installer.|

Results are selected guardian fields, with local path prefixes removed.
The serial extracts retain only agentOS ARM lines. Timing measures host
launch through QMP quit in the arm2 run, including the polling interval.
There is no Pi boot time, migration measurement or scheduling guarantee.

* Direct and FAT boots on one emulated Cortex-A57 reached the successor.
  Overread, overwrite and overfresh required specific errors. The CPU
  control required ongoing heartbeats without worker entry. The virt FAT
  capture was rejected as Pi evidence with missing RPI 5 Model B marker.
* For stale.serial, in a disposable source copy delete only the observer's
  slot reset in boards/rpi5/probe.c. Build with the command below from that
  copy. Require successor FAILED and no PASS before the four-second
  timeout. The timeout terminates the probe and cannot establish failure
  detection by itself. The ordinarily built image must pass.
* For mixed, copy XD1SPa/boot-kit to a private temporary directory,
  overwrite only virtboot.bin with the HwWYu0 version, recompute all four
  entries in SHA256SUMS and point BOOT_KIT_SHA256 at the new manifest
  digest. Run make qualification-rehearse using that BOOT_KIT. Require
  rejection before decompression. Matching legacy media still passed.
* With ARM_INPUTS set as in the runbook, an independent build in an empty
  directory using make -f "$ARM_INPUTS/boards/rpi5/media.mk" reproduced
  both pi.raw and virtboot/u-boot.bin byte for byte against the ARM run.
  Compare those to agentos-pi5b.raw and virtboot.bin in arm.sha256.
  The provisioned 16 GB disk has its own digest in disks.sha256.

```sh
make -f boards/rpi5/probe.mk SDK="$SDK" TARGET=qemu_virt_aarch64 OUT="$PWD/out"
timeout -k 2 4 qemu-system-aarch64 -machine virt,virtualization=on,secure=off,highmem=off \
  -cpu cortex-a57 -accel tcg -m 2G -smp 1 -nodefaults -display none -monitor none \
  -serial stdio -device loader,file="$PWD/out/agentos.img",addr=0x70000000,cpu-num=0,force-raw=on
```

SDK points to the extracted microkit-sdk-2.3.1 directory. Keep negative
images off hardware. The automatic writer and all its targets were tested
in QEMU only. Neither the HP nor a physical Pi was booted or modified.

The final qualification-efi-install rerun with XD1SPa passed in 114188 ms.
The resulting install.img matched the archived RNAYPa writer byte for
byte. This checks rollback of the QEMU test media only.
