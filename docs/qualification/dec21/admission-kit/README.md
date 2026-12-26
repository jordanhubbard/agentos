# HP desktop and Pi 5B admission kit

[Issue 450](https://github.com/jordanhubbard/agentos/issues/450) ·
[Acceptance](../../acceptance.md#hp-and-pi-admission-media) ·
[Build and replay](../../runbook.md#hp-and-pi-admission-media)

## Scope

The new Make target substitutes the local [Arm admission workload](../arm-flood/README.md)
for the earlier Pi probe. It leaves the desktop target and earlier kits
available. Six Microkit PDs share one core with one active worker slot.
Only the QEMU virt variants executed this workload. The optional serial
operator image remains separate from the Pi disk.

The [desktop capture](desktop.jsonl) used EPYC-Milan-v2 TCG. The USB
boot produced its first display marker at 7111 ms without UART or
debugcon. The tampered nameserver failed admission in the serial control.
The [Arm runs](arm.jsonl) include direct and FAT boots. Both [serial
extracts](serial.txt) show eviction, a second worker fault and 4096
stable checks. These are local experiments. Neither machine joined a
physical cluster. No new verification claim applies to the kernel,
firmware, host or userspace.

## Evidence

[Versions](versions.txt) ends with the source parent and local Linux
scratch base. [Selected overlay](final.sha256) was copied and verified
before execution. Narrative documentation followed. Earlier passes used
the [build delta](build-delta.sha256) before SD testing was integrated
and the [SD delta](sd-delta.sha256) before the reader lookup was
consolidated. All three produced identical [source media](sources.sha256).
The last two also agree on [Arm hashes](arm.sha256). The expanded Pi
disk was identical across all three. GPT identifiers varied on x86.

Run `cargo test --offline -p xtask`, `make qualification-desktop-write`
and `make test-host policy-check` for the [component checks](checks.txt).
The ignored SATA test ran separately. Existing C warnings are retained.
The changes are host tooling only. No new OS gate result is claimed.

The [previous archive](legacy.json) passed unchanged. For the
[mixed reader control](mixed.json), replace only its virtboot.bin
with the admission reader in a disposable copy, regenerate SHA256SUMS
over agentos-*.raw.zst, provision.json and virtboot.bin in that order,
and supply the new manifest digest. The expected error occurred before
publishing raw-disks. Both guarded profiles retain separate loader,
length and digest checks. Earlier unguarded profiles remain excluded.

## Local transport

[Three builds](builds.jsonl) include the [final rehearsal](kit.json).
The private archive is under
`_build/evidence/admission-3ekKwy/agentos-hp-pi5b-admission.tar`.
Its [external checksum](archive.sha256) covers 5488640 bytes.
Recreate using the [SD packaging procedure](../export-sd/README.md)
with the admission boot-kit, the matching pair/arm/raspi4b.dtb,
and updated usage text. No writer or proprietary guest is included.
Keep the lab bundle private.

```sh
set -eu
proof="$PWD/docs/qualification/dec21/admission-kit"
media="$PWD/_build/evidence/admission-3ekKwy"
(cd "$media" && sha256sum --strict -c "$proof/archive.sha256")
lab=$(mktemp -d /var/tmp/admission.XXXXXXXX)
tar xf "$media/agentos-hp-pi5b-admission.tar" -C "$lab"
export TMPDIR=/var/tmp AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
export BOOT_KIT="$lab/boot-kit" AOS_SD_DTB="$lab/raspi4b.dtb"
export BOOT_KIT_SHA256=$(cut -d' ' -f1 "$proof/kit.sha256")
(cd "$BOOT_KIT" && sha256sum --strict -c "$proof/kit.sha256" && sha256sum --strict -c SHA256SUMS)
BOOT_KIT_EXPORT=sd timeout -k 15 650 make qualification-rehearse
```

The [archive replay](export.json) took 51.938 seconds. The SD controller
read 2840576 bytes covering all 5518 payload sectors with zero writes.
U-Boot matched the payload and refused the emulated Pi 4. Verification
used a 16 GiB overlay and the original 16 GB backing. Check the
[raw hashes](disks.sha256) in the resulting raw-disks directory.
