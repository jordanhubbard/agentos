# v0.9.0 diagnostic boot media

[SDK selection](https://github.com/jordanhubbard/agentos/issues/533) ·
[PC99 source qualification](https://github.com/jordanhubbard/agentos/issues/534) ·
[Reproduction](../../runbook.md#hp-and-pi-admission-media)

## Two independent failures

The [release revision and tools](versions.txt) produced the PC99
survivor image. With MICROKIT_SDK pointing at the four-board agentOS
SDK, [the first build](build1.json) then failed at the Pi composition.
[All six input files](wrong-sdk.log.gz) passed SHA-256 verification.
Despite the absolute path to the upstream Microkit executable, the
inherited SDK selected a different board database. Both the
[probe](before-probe.log) and [admission](before-admission.log)
recipes rejected rpi5b_2gb.

Each recipe and the two independent Rust composition calls now set
the tool's SDK root explicitly. The [regression](sdk-test.log.gz)
checks the SHA-256 of the offline SDK archive before extraction.
It compares both images for each of rpi5b_2gb and qemu_virt_aarch64
with a clean environment and a conflicting MICROKIT_SDK. An empty
SDK selection with a valid inherited path must fail before creating
the output. Run `make qualification-pi-sdk` with ARM_INPUTS set.

The [release retry](release.json) unset MICROKIT_SDK and retained
the four-board path as SEL4_SDK. [The SDK fix](patched.json) used
the conflicting environment. Both reached provisioning and rejected
the same unrecognized PC99 source before publishing boot disks.
The [diagnostic hashes](release.sha256) matched across both builds.

## PC99 enrollment boundary

[Two builds](compare.log) passed GPT verification, extraction and
byte comparison of EFI/BOOT/BOOTX64.EFI against the generated
executable, and comparison of the whole source disks. Both builds
booted optical, port and USB paths in QEMU Q35 TCG with
EPYC-Milan-v2. Neither USB run had UART or debugcon. Both rejected
a deliberately modified nameserver. TCG warns about unsupported CPU
features. These tests do not establish execution on the HP Ryzen.

The new entry couples the 66 MiB source disk with its exact 64 MiB
EFI partition at offset 1 MiB. It belongs to the Full HD survivor
profile. Cluster input selection still uses the original table.
The [subsequent EFI rehearsal](../efi-management/) enrolls one
manifest separately from this build. The provisioner
[refused](tamper.json) a [copy](tamper.sha) after replacing the
first byte of its EFI partition with zero. No boot-disks directory
appeared. All negative runs report zero remaining children and
scratch removal.

For an independent check run `sgdisk -v agentos-pc99.raw` and
`dd if=agentos-pc99.raw bs=1M skip=1 count=64 status=none | sha256sum`
from the pair's pc99 directory. Extract with
`mcopy -i agentos-pc99.raw@@1048576 ::/EFI/BOOT/BOOTX64.EFI - | cmp - agentos-pc99.efi`.
Use only a copy of the positive disk in a private temporary diagnostics
directory for corruption tests. The separate negative ISO must never
leave the build environment.

## Rehearsal and checks

The [fresh kit](final.json) used identical release diagnostic sources.
The host provisioner installed them into new regular files with test
geometries of 8,000,000,000 and 16,000,000,000 bytes. The [PC99
log](pc99.jsonl.gz) covers the USB display marker without a serial
port. [Arm admission](arm.jsonl.gz) passed on Arm virt both
[directly](node.serial.gz) and [from FAT](node-fat.serial.gz).
The separate [Arm probe](probe.json) passed. The [Pi payload](inputs-built.sha256)
targets rpi5b_2gb. QEMU did not execute that payload.

The [provisioner](provision.jsonl.gz) and [initial rehearsal](rehearse.jsonl.gz)
ran before publishing the kit. A private copy in the shared workspace
was verified with the following SHA-256 for [the manifest](kit.sha256).

    063b4df74840c5a1fc9efc10ad1cf2e80420af86258d01728fbf9476ab1c133a

[Export from that copy](rehearsal.json) reproduced both [raw disks](raw.sha256).
The [SD check](export.jsonl.gz) read the Pi payload, verified its bytes
and refused execution on raspi4b. It recorded zero SD writes. A
[longer archive](damaged.json) and a [same-length edit](content.json)
were rejected without raw disk publication. To repeat the negative
controls, copy the boot-kit directory twice, append one zero byte to
the compressed Pi disk in one copy and replace its first byte with zero
in the other. Retain the original manifest and trusted digest. Run
`BOOT_KIT_EXPORT=raw make qualification-rehearse` on each copy.
Both must fail with scratch removed and no live child processes.

The [transport inventory](transport.sha256) also covers the positive
ISO, two local receipts and a Pi 4 test DTB used exclusively for the
refusal test. Do not copy that DTB to the Pi 5 card. These digests
identify this build only. Keep an independent trusted record for each
new build. Public release assets are unchanged.

Run `cargo test --locked --offline -p xtask --lib qualification::provision`
for the [15 provisioning tests](unit.log.gz). [make test-host](host.log.gz)
also passed. The [management VM](../../dec21/management/README.md)
remains a separate trust boundary. No direct SSH endpoint, physical
device access, installed cluster membership or AMD virtualization is
established by these tests.

The [invalid archive test](sdk-bad.log.gz) used an ARM_INPUTS
directory containing a text file named sdk.tar.gz. It failed the
checksum before extraction. The [OS gate](gate.log.gz) passed 47
QEMU checks, 27 Arm virt, 10 RV64 virt and 10 generic x86-64.
Reproduce with `timeout -k 20 1600 taskset -c 12-19 make gate`
in the standard four-board environment. The gate covers the base OS.
The media-specific evidence comes from the separate kit and export
runs above. No physical device was written or booted.
