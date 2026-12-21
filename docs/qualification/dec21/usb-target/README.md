# USB device admission for the diagnostic writer

[Issue 438](https://github.com/jordanhubbard/agentos/issues/438) ·
[Acceptance](../../acceptance.md#usb-transport-admission-for-diagnostic-installation) ·
[Reproduction](../../runbook.md#usb-only-uefi-diagnostic-writer) ·
[Trust boundary](../../../TCB.md#offline-uefi-tools)

## Failure and change

Before this change the writer could select a correctly enrolled blank
internal disk. The earlier blank internal sentinels did not test a
matching enrollment. The current [firmware](../../../../boards/installer/install.c)
checks device path type, length, order and termination on every matching
whole disk before the first write. It stops on a marked unsupported
path. The permitted subset requires a PCI controller followed by USB.
The tag and geometry alone identify the intended image, not the device
owner. Neither the old nor new writer can prove physical removability.
Do not boot these automatic writers on physical hardware.

## Evidence boundaries

The [harness](../../../../xtask/src/qualification/provision/efi.rs)
built two independent FAT files in private scratch. Each contains both
UEFI architectures. The outer loader events record the USB build.
Only that image can reach the export path. The other uses a PCI-only
test predicate and stays in guardian scratch. The read-only inventory
is a third, separate program. These programs execute before seL4.
The USB and PCI transport decisions have no effect on runtime PDs.

| Trial | Program and device |
|---|---|
| deny-sata, deny-nvme, deny-virtio | USB writer under OVMF, marked internal or paravirtual disk |
| deny-arm-virtio | USB writer under AAVMF, marked paravirtual disk |
| absent, stale, size, ambiguous, occupied | USB writer and USB target |
| write-pc99, write-pi5b-usb | USB writer under OVMF with SATA and NVMe sentinels |
| write-pi5b | USB writer under AAVMF, USB target |
| readonly, write-virtio, injected I/O errors and retries | Private PCI fixture with virtio-blk |
| inventory-pc, inventory-screen, inventory-arm | Read-only inventory, USB and applicable internal devices |

Only the test fixture exercises the injected flush failures. USB
returned success with zero observed backend flushes. Cache visibility
does not establish power-loss safety. The USB writer uses the same
record, gap, header and readback code as the fixture. The transport
and firmware block drivers differ. Invalid device path coverage also
includes [host tests](../../../../tests/platform/test_efi_body.c).

## Inputs and commands

The first two [version lines](versions.txt) give the parent revision
and local NVMe base. All four local trees matched the [overlay](first.sha256)
with the parent repository configuration. Use parent copies of TCB.md,
results.md and decisions.md and this change's acceptance text for the
pre-run overlay. [Host checks](checks.txt) cover the C component case,
Rust suite, host suite, language policy and the ignored SATA test run
explicitly. Optional remoteos-sdl was absent. These are pre-OS changes.
No integrated OS gate was run for this change.

```sh
make qualification-efi-body
cargo test --offline -p xtask
make test-host policy-check
make qualification-desktop-write
```

Use the runbook commands for inventory and both geometries. The
[run index](runs.txt) records profile, directory and elapsed ms. JSON
files are guardian results. The JSONL excerpts include selected firmware
messages, checks, QMP counters, image identities and desktop boots.
For each .img extract EFI/BOOT/BOOTX64.EFI and EFI/BOOT/BOOTAA64.EFI
using mcopy and prefix the local filenames with inventory- or install-
for comparison with the loader digests. Different capacity runs generate
their own image identifiers and pins.

## Results

| Scenario | Elapsed ms | Observed |
|---|---:|---|
| [Inventory](inventory.json) | 69950 | Both architectures and the full HD display-only PC passed. |
| [Small layout](sized.json) | 122617 | 101187072-byte PC and 108004864-byte Pi layouts passed. |
| [Pinned full layout](install.json) | 312801 | 8000000000-byte PC and 16000000000-byte Pi layouts passed. |

Both [small](sized.jsonl) and [full](install.jsonl) runs rejected
enrolled SATA, NVMe and both virtio targets with zero writes and
unchanged host comparisons. Full PC99 USB read 16005177856 bytes.
Each full Pi USB trial read 32003498496 bytes. The fixture reported
two completed flushes on its successful virtio write. All three
guardians removed scratch and reported no remaining children.

The pinned PC output booted on the Q35 EPYC-Milan-v2 diagnostic
profiles with no UART. Both UEFI architectures independently wrote
the same Pi disk digest. U-Boot on ARM virt read and hashed 2843660
bytes from its FAT partition without executing the Pi payload. No
HP or Pi 5 hardware, guest migration or on-board cluster service
was tested here.

The private handoff lives under _build/evidence/uefi-jDGMGk. Both
compressed files were decompressed and compared byte for byte. All
[files](media.sha256) matched after copying. The [inventory](inventory-loaders.sha256),
[full](install-loaders.sha256) and [small](sized-loaders.sha256)
loader hashes matched their own builds. Both writer loader pairs
differed from the private fixtures. Treat all earlier automatic writer
artifacts as superseded. See [usage and restrictions](USAGE.txt).
