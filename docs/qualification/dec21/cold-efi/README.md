# Independent firmware boot after diagnostic installation

[Issue 440](https://github.com/jordanhubbard/agentos/issues/440) ·
[Acceptance](../../acceptance.md#fresh-uefi-disk-check) ·
[Reproduction](../../runbook.md#fresh-uefi-disk-check) ·
[Authority](../../../TCB.md#offline-uefi-tools)

The [reader](../../../../boards/installer/verify.c) has a separate EFI
entry point. It shares the [USB device-path parser and record
comparison](../../../../boards/installer/image.h) with the writer.
Only firmware Block I/O reads are issued by the reader. Nothing in
firmware strips write authority. Dedicated lab media remain essential.

The [scenario](../../../../xtask/src/qualification/provision/efi/verify.rs)
creates the disks from enrolled blanks. It waits for each writer VM
to shut down and exit before starting a new QEMU TCG process with
fresh firmware variables. Both applications use the same embedded
references. Host hashes independently check the disk against the
pinned kit. Host page cache and the storage stack survive VM exit.

| Target | Firmware and machine | Bytes read in fresh boot | Writes |
|---|---|---:|---:|
| PC99 8 GB | OVMF Q35 EPYC-Milan-v2 | 8000060416 | 0 |
| PC99 8 GB without UART | OVMF Q35 EPYC-Milan-v2 | 8000060416 | 0 |
| Pi 5B 16 GB | AAVMF virt cortex-a57 | 16000013312 | 0 |

Firmware probes add reads. The [display samples](frames.sha256)
matched the reviewed PC99 status at 1920×1080, 8007 ms apart.
A preliminary attempt using the local timeout wrapper produced no
frame. Direct HMP with /usr/bin/timeout produced two matching frames
on a read-only reference disk. The acceptance test uses QMP and
writable targets throughout. AAVMF verifies bytes as a provisioning
machine. The Pi payload is never executed here.

## Local evidence

The first two lines of [versions](versions.txt) identify the development
parent and scratch checkout base. The [final overlay](final.sha256)
was verified in both cancel and tests before reporting. Documentation
was updated separately. Run make qualification-efi-body, cargo test
--offline -p xtask, make qualification-desktop-write and make test-host
policy-check for the [component checks](checks.txt). The optional
remoteos-sdl binary was absent. No kernel or runtime behavior changed.

Under /home/jkh/.cache/agentos/next.ftY9dNpZ/period/preflight the
gate/_build/evidence/rehearse-32doSf [trial](trial.sha256) wrapper
exited 143. Its surviving worker passed in 259110 ms without the VGA
gate. The final run is cancel/_build/evidence/rehearse-WcJW0A.

The [final run](result.json) passed in 279550 ms with no children
left and scratch removed. The [event extract](events.jsonl) records
refusal of SATA and ambiguous disks and three independent bit flips.
Byte 100 failed the header check. Byte 134217728 in an implicit zero
gap and byte 7999999999 failed body checks. The last case read
8000056320 bytes. All [disk hashes](disks.sha256) matched the pinned
kit before and after verification and after reversing the corruptions.

The private package on madmax is _build/evidence/uefi-check-WcJW0A.
Both [extracted loaders](loaders.sha256) matched the outer build
events and differed from the writer binaries. Both writer loaders
matched the [previous build](../writer-display/install-loaders.sha256).
The raw and decompressed exports matched the tested image byte for
byte. Check [media hashes](media.sha256) and [usage](USAGE.txt).
No physical persistence, board boot or cluster installation is implied.
