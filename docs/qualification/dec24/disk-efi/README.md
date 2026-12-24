# EFI disk boot in the Intel VMX guest

[Issue 484](https://github.com/jordanhubbard/agentos/issues/484)
extends the [installed Rocky test](../../dec23/guest-disk/README.md).
Use the [Intel setup](../../runbook.md#intel-installed-distribution-tests)
and pinned ISO, OVMF and Cargo.lock. This test also needs grub-mkstandalone
and its x86_64-efi modules (GRUB 2.14-2ubuntu2.1 on this host), mtools
and dosfstools 4.2. Build on a private local filesystem. Never use a device
path. The fixture contains guest secrets and is unsuitable for distribution.

```sh
# On the original Rocky-only commit c5e5b87750
sha256sum -c docs/qualification/dec24/disk-efi/rocky.sha256
TMPDIR=/var/tmp timeout -k 20 2700 make qualification-rocky-efi
```

The offline builder uses Anaconda and the pinned ISO kernel and initrd.
It checks the 8 GiB disk and its MBR, then appends a private 128 MiB
FAT32 partition containing EFI/BOOT/BOOTX64.EFI. The GRUB configuration
loads Rocky's installed kernel and generated initramfs from ext4 on the
first partition. The kernel version is fixed. A kernel upgrade needs
new loader configuration.

The separate agentOS VMX run uses the disk alone. The EFI profile
selects the fixed primary 2 GiB, one-vCPU PCI machine with the v2
CPU check and restricted virtual network. Host inheritance supplies
the hardware and console requirements. The VMM links no fw_cfg
kernel, command line, initrd or external payload manifest. The operator
controls the entire disk. A writable guest may change its next boot.
The ISO pin authenticates neither later disk contents nor a guest's
console claims. There is no Secure Boot or guest attestation claim.
The original direct profiles retain their artifact checks.

## Diagnosis and controls

[Diagnostic attempts](probes.txt) used a private development build.
After an initial timeout, Lfe2Gu sampled each function's BAR, command
and status in the three boot diagnostic words instead of byte counts.
The disk was at 0x80001000 with status zero. The upstream
[EDK II driver](https://github.com/tianocore/edk2/blob/5e47ab63d5dc9ac02177a1b5821e7f931e3fb914/OvmfPkg/Virtio10Dxe/Virtio10.c#L1021-L1027)
checks the subsystem ID. The EFI machine advertises 0x1042 on the
disk only. vYH0kV then stopped at queue enable, BAR offset 0x1c.
[EDK II accepts the advertised size](https://github.com/tianocore/edk2/blob/5e47ab63d5dc9ac02177a1b5821e7f931e3fb914/OvmfPkg/Virtio10Dxe/Virtio10.c#L714-L735)
without a write. The device now initializes and resets the size to
128 and checks the full ring extents. These upstream links explain the
interface. They do not identify the exact source of the pinned OVMF binary.

5wSbcU reached block status 15 but timed out after formatting FAT
in place with a cluster-count warning. A separate FAT file formatted
with one sector per cluster reached login in the prototype. This is
a working recipe. The exact firmware FAT limit remains unknown.

The [negative control](missing-loader.txt) used another copy of the
earlier installation with the same MBR layout and a blank FAT partition.
It exited 1 as expected at the 65-second diagnostic deadline, with
zero boot bytes for all three fw_cfg items and zero console bytes.
The ordinary diagnostic fields were restored for this run. To repeat,
use a disposable copy of the EFI test image in an initialized checkout.

```sh
test -f "$fixture" && test "$(stat -c %s "$fixture")" = 8724152320 || exit 1
tmp=$(mktemp -d)
cp --sparse=always "$fixture" "$tmp/empty.raw"
truncate -s 8G "$tmp/empty.raw"
truncate -s 128M "$tmp/blank.fat"
mkfs.fat -F32 -s 1 "$tmp/blank.fat"
cat "$tmp/blank.fat" >> "$tmp/empty.raw"
X86_BOOT_SNAPSHOT_SECONDS=65 cargo xtask qemu-test --board x86_64_generic_vtx \
  --guest-os none --assert-vmx-exit --assert-firmware-reset --assert-x86-linux-login \
  --x86-boot-profile rocky-amd64-efi.toml --x86-block-image "$tmp/empty.raw" \
  --x86-block-write --timeout-secs 140
```

An arbitrary failure is insufficient. Check the VMX report for diagnostic
reason 0x425544 and the stated zero lengths. This is a bounded observation.

## Rocky results

[Run BWhIei](rocky.json) took 316.431 s with
[these changes](rocky.sha256) over 0671d51adc. The
[events](rocky.jsonl) and [console excerpt](rocky-console.txt) show
the EFI image hash, disk boot argument, both partitions, root switch
and login. The guest VMM ELF was 569984 bytes. nm showed no
_binary_x86_boot symbols. Process 3009039 exited through the login
harness with no remaining children. Separate process 2723677 passed
the unchanged direct login assertions on a private copy of the earlier
8 GiB installation. Neither probe authenticated a user or exercised
post-login updates through this EFI loader.

## Partitioned NixOS

[Issue 485](https://github.com/jordanhubbard/agentos/issues/485)
uses the same EFI machine. Use the [installed NixOS setup](../../runbook.md#intel-installed-distribution-tests)
and EFI tools listed above. Check the current combined source hashes
instead of the historical Rocky-only overlay when using the shared builder.

```sh
sha256sum -c docs/qualification/dec24/disk-efi/combined.sha256
TMPDIR=/var/tmp timeout -k 20 3600 make qualification-nixos-efi
```

The original ext4 installation uses /dev/vda. The EFI variant
builds the same release with /dev/vda1 and records the exact
configuration inside the root. The first discovery run 9BJPua
failed the old closure check. The next run mdGVQr failed the old
initrd digest check. The kernel digest remained unchanged.
The [separate profile](../../../../guest-profiles/nixos-amd64-efi.toml)
records the new system and initrd, leaving the existing direct profile
unchanged. A first shared-builder compilation failed due to a missing
Read import, fixed before launching the qualification.

The host verifies the kernel and initrd copied from the new closure,
places them under /boot and builds an 8 GiB ext4 filesystem. It stages
that filesystem starting at sector 2048 of a new sparse file and
appends the EFI partition at sector 16779264. GRUB reads both files
from the first partition. The NixOS generation is fixed in the EFI
application. Changing the active system link alone cannot upgrade
this loader. The builder needs additional free space for both disk files.

[Run 9OdBSi](nixos.json) took 241.563 s from the qualification
harness start, including provisioning. [Selected events](nixos.jsonl)
and [console excerpt](nixos-console.txt) show the guest-selected
boot path and login. The guest reported errors for the ACPI global
lock and RTC event. Neither feature is qualified. The direct and EFI
NixOS builds both warned about libcrypt resolution in initrd generation.
The new profile proved a login prompt only. The SSH and package upgrade
tests on the original root do not transfer to it.

## Regression scope

The [host checks and board markers](regression.txt) record passing
locked xtask, test-host and policy checks for both overlays over
0671d51adc. The full gate on the Rocky overlay passed 25 ARM,
10 generic PC and 10 RISC-V checks. The subsequent shared builder
changes only host qualification and guest profile inputs. The target
C and kernel build inputs match the preceding gate. The combined
overlay passed the NixOS EFI run above, a [fresh Rocky installation
and EFI boot](rocky-combined.json) in 344.386 s and an [original NixOS
direct installation and boot](nixos-direct.json) in 275.043 s.
All three reported successful cleanup. No physical test was attempted.
