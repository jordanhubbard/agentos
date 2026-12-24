# Offline EFI bootloader exchange under nested Intel VMX

[Acceptance](../../acceptance.md#offline-grub-upgrade-and-rollback-494) ·
[Issue 494](https://github.com/jordanhubbard/agentos/issues/494) ·
[Implementation](../../../../xtask/src/qualification/grub.rs)

## Contract and recovery

The operator controls the stopped private regular file, both Ubuntu
GRUB builds, the firmware and the signing inputs for the lab.
The guest has a separate pinned SSH identity. The EFI program supplies
a version marker to Linux. Require that exact marker in early boot
and in /proc/cmdline over SSH. The marker corroborates the offline
byte comparison. It is not a hardware measurement. No Secure Boot
or malicious hypervisor resistance is claimed.

One trial has a disposable login probe and three authenticated
disk-only boots. Each authenticated session requires the package and
durability checks, unique boot ID, stable identity and guest poweroff.
After the first S5, flip a byte in an in-memory candidate and require
digest refusal before writing. Install the intact 2.14 program, boot
it, restore 2.12 after the next S5, and boot the restored program.
The host checks the entire ESP after each boot against the expected
slot and existing pinned OVMF variable policy.

The FAT allocation is specific to this lab. Zero padding gives the
older 3,239,936-byte standalone loader the same 3,862,528-byte slot
as the newer one. Require an exact match at ESP offset 2,083,328,
sync the replacement and verify all bytes before boot. A different
allocation, binary size above this limit, or stale incumbent fails.
A power cut during an in-place write can destroy the boot path.
Discard the disposable run and rebuild from pinned inputs on error.
Never point this lab at real media. This exercises an operator-managed
loader change with a fixed kernel. The [Rocky kernel trial](../rocky-kernel/README.md)
exercises a separate change with a fixed loader.

## Initial failure and timer change

The [first Rocky run](first.json) stopped on [VM exit 30](first.txt)
at RIP 0x7de6e4ff with qualification 0x430040. In the Ubuntu 2.12
kernel.img disassembly, grub_tsc_calibrate_from_pit at offset 0x74e4
issues an immediate byte OUT to port 0x43 at 0x74ff after loading
0xb0. This is consistent with the exit. The original model accepted
only channel 0 shutdown at this port. The revised single-vCPU PCI
model permits binary channel 2 mode 0 and low/high count writes on
0x42. Bit 0 of 0x61 gates elapsed guest PM ticks, with three PM
ticks per PIT tick. Bit 5 reports terminal count. No IRQ0, physical
speaker access, periodic modes or count reads are added. Host tests
cover completion, gate pause, zero count, malformed widths, isolation
and reset. A successful guest boot alone cannot establish which
calibration fallback ran.

## Reproduce

Use the [EFI setup](../efi-transfer/README.md), Linux x86-64 with
nested Intel VMX, private storage, GNU make, dpkg-deb and the pinned
Cargo lock. GRUB packages remain external. The older pair was checked
against the Ubuntu Noble signed InRelease and main amd64 Packages
index. The newer pair came from the Ubuntu Resolute apt indexes.
Use a verified cache if the archive rotates. This test executes the
pinned tools extracted into private scratch and leaves the host
bootloader untouched.

```sh
set -eu
export TMPDIR=/var/tmp
unset AOS_TEST_ROCKY_KERNEL AOS_ROCKY_STAGE AOS_TEST_EFI_MOVE AOS_GRUB_EXPECT
export AOS_TEST_GRUB=$(mktemp -d)
pins=$PWD/xtask/src/qualification/grub.sha256
(
  cd "$AOS_TEST_GRUB"
  while read -r digest package; do
    case "$package" in
      grub-efi-*) source=grub2-unsigned ;;
      *) source=grub2 ;;
    esac
    curl --proto '=https' -fsSL --max-time 120 \
      "https://archive.ubuntu.com/ubuntu/pool/main/g/$source/$package" -o "$package"
  done <"$pins"
  sha256sum --strict -c "$pins"
)
make test-x86-config-host
timeout -k 20 4800 make qualification-rocky-efi-session
timeout -k 20 4800 make qualification-nixos-efi-session
```

## Observed outcomes

|Guest|Complete elapsed|Authenticated versions|Evidence|
|---|---:|---|---|
|Rocky 9.9|867.282 s|2.12, 2.14, 2.12|[Result](rocky.json), [events](rocky.jsonl), [guest checks](rocky.txt)|
|NixOS 26.05|909.441 s|2.12, 2.14, 2.12|[Result](nixos.json), [events](nixos.jsonl), [guest checks](nixos.txt)|

The two successful trials used the same [source overlay](overlay.sha256)
on 5de608eee5. The Rocky scratch checkout started on af21ef7616,
before the separate ARM management test change. The host tests,
policy checks, xtask (395 main binary tests passed, one ignored)
and [45 board regressions](gate.txt) passed. Each authenticated
session checked installed packages, retained data and pinned SSH.
The earlier [NixOS trial](before.json) also passed on the
[pre-timer overlay](before.sha256) over af21ef7616 in 956.100 s
([events](before.jsonl), [guest checks](before.txt)). The timer
fallback is conditional. An earlier passing run does not rule out
the port failure seen on Rocky.
