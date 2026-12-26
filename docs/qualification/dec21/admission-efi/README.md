# UEFI qualification of the admission media

[Issue 451](https://github.com/jordanhubbard/agentos/issues/451) ·
[Admission archive](../admission-kit/README.md) ·
[Offline trust boundary](../../../TCB.md#offline-uefi-tools)

The [firmware harness](../../../../xtask/src/qualification/provision/efi.rs)
selects a single additional reviewed manifest. Before enrollment the
[verifier rejected this kit](before.json). After enrollment the writer
still [rejected the other build](unreviewed.json) from boot-kit-Cc9yWi
with its own correct manifest digest. The identical source FAT hashes
alone cannot authorize a new firmware writer.

Use the [kit environment](../admission-kit/versions.txt) and the
[firmware overlay](firmware.sha256) on the same scratch base. The
[component checks](checks.txt) used the same commands as the kit.
Reproduce on local Linux x86-64 storage after extracting the private
archive as in the kit procedure. Preserve the pinned BOOT_KIT and
BOOT_KIT_SHA256 from that procedure.

```sh
set -eu
unset BOOT_KIT_EXPORT PAIR_INPUT PC99_BYTES PI5B_BYTES AOS_EFI_PROVISION
proof="$PWD/docs/qualification/dec21"
tools="$PWD/_build/evidence/uefi-admission-3ekKwy"
work=$(mktemp -d /var/tmp/efi-admission.XXXXXXXX)
(cd "$tools" && grep '  deps/' "$proof/admission-efi/media.sha256" | sha256sum --strict -c -)
dpkg-deb -x "$tools/deps/qemu-efi-aarch64_2025.11-3ubuntu7.4_all.deb" "$work/dep"
(cd "$work" && sha256sum --strict -c "$proof/installer/firmware.sha256")
export AAVMF_DIR="$work/dep/usr/share/AAVMF"
export GNU_EFI_SOURCE="$tools/deps/gnu-efi_4.0.0.orig.tar.gz"
timeout -k 20 1600 make qualification-efi-install
timeout -k 20 1600 make qualification-efi-verify
```

These tests own all targets as disposable regular files. The writer
starts automatically. Never boot it on actual hardware. A USB device
path and enrollment sector cannot identify a safe physical target.
Firmware readback and cold VM restarts cannot demonstrate power-loss
durability. The verifier uses a separate EFI entry point and still
depends on trusted firmware and the host.

## Cold verification

The [fresh reader](verify.json) passed in 291.774 s. Its
[event extract](verify.jsonl) records the separate QEMU exits after
writing, cold OVMF and AAVMF verification of the complete 8 GB and
16 GB files, and refusal of SATA and ambiguous targets. The reader
detected flips at offsets 100, 134217728 and 7999999999 in the desktop
disk. Both restored files passed SHA-256 comparison. The two
[extracted loaders](verify-loaders.sha256) match the build events.

## Installation

The [writer suite](install.json) took 729.996 s. The [event extract](install.jsonl)
records refusal of SATA, NVMe and both virtio targets by the USB writer.
A distinct private PCI fixture supplied the successful virtio control
and injected storage errors. Body and header flush failures, final
header mismatch, interrupted reads and writes all failed closed on
retry. A header failure can leave a complete-looking disk. Quarantine
it even when the next launch refuses it.

Both OVMF and AAVMF produced the same 16 GB Pi USB disk. Its hash and
the 8 GB desktop hash match the [independent SD export](../admission-kit/disks.sha256).
The [installed desktop](boots.jsonl) booted on EPYC-Milan-v2 under
TCG with no UART. The SATA and NVMe controls stayed unchanged.
Arm virt U-Boot hashed the 2825196-byte Pi file without executing it.
No Pi firmware, RP1, physical display or USB controller was qualified.

Private tools are in `_build/evidence/uefi-admission-3ekKwy`.
See [usage](USAGE.txt) before handling them. The inventory image
comes from the earlier [USB inventory](../usb-target/README.md).
The archive excludes the private PCI fixture. Both compressed EFI
images were decoded and compared against their respective 64 MiB
originals. The [writer loaders](install-loaders.sha256) match the
two USB build events. Use the independent [file hashes](media.sha256).

```sh
(cd "$tools" && sha256sum --strict -c "$proof/admission-efi/media.sha256")
for name in install verify
do
    zstd -dc "$tools/$name/$name.img.zst" > "$work/$name.img"
    for loader in BOOTX64.EFI BOOTAA64.EFI
    do
        mcopy -i "$work/$name.img" "::EFI/BOOT/$loader" "$work/$name-$loader"
    done
    (cd "$work" && sha256sum --strict -c "$proof/admission-efi/$name-loaders.sha256")
done
```
