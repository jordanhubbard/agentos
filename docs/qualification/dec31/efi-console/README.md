# EFI console discovery on read-only inventory media

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Parent](base) · [Versions](versions) ·
[Runbook](../../runbook.md#usb-firmware-inventory-and-diagnostic-installation)

For the HP plan, arrange display capture independently of USB serial.
The [inventory program](../../../../boards/installer/inventory.c)
reports the number of handles exposing the UEFI Serial I/O protocol,
device-path hints and current console text dimensions. See
[UEFI 2.11 console protocols](https://uefi.org/specs/UEFI/2.11/12_Protocols_Console_Support.html).
It does not configure ports or send test data to arbitrary devices.
Output goes through firmware ConOut. A count of zero describes this
firmware at this instant. A nonzero count cannot establish routing.

USB, USB class and USB WWID messaging nodes are USB hints. The path
walk stops at 64 nodes. Other means no recognized transport was
found. Unknown indicates an unavailable path or failed query. Record
the entire display, compare any serial transcript separately and
preserve gaps through boot and reboot. Verify the independent SSH
management environment separately.

## Observations

The [four boots](pair.gz) took 91.881 seconds including build and
cleanup. All reported 240 columns by 56 rows. The display cases
matched reviewed 1920×1080 frames twice at least eight seconds apart.

| Machine | Serial handles | Serial result | Frame |
|---|---|---|---|
| q35, USB adapter only | 0 | Attached by QMP at shutdown, empty capture | [USB](inventory-usb.ppm.gz) |
| q35, no adapter or UART | 0 | No UART | [Display](inventory-screen.ppm.gz) |
| q35, built-in UART | 1 other | [Complete](inventory-pc.log.gz) | [UART](inventory-pc.ppm.gz) |
| Arm virt, UART | 1 other | [Complete](inventory-arm.log.gz) | No display check |

The USB adapter used a dedicated file backend with the built-in UART
disabled. The [harness](../../../../xtask/src/qualification/provision/efi.rs)
checks for an empty regular file after QEMU exits. This is a negative
result for the emulated adapter and pinned OVMF combination only.
QMP attachment does not establish a working driver or end-to-end cable.

[Events](events.jsonl.gz) include all 14 disk counter records with zero
writes. USB targets matched their originals. SATA and NVMe sentinels
remained zero. [Cleanup](result.json) left no children or scratch.
The [64 MiB FAT image](media.sha256) was retained privately. Both
[loaders](loaders.sha256) matched after extraction from the final
[filesystem](contents.txt). The earlier inventory digest belongs to
the earlier program. No automatic writer, target OS, physical hardware,
Pi firmware boot or post-EFI access was exercised. No OS gate was run.

The unchanged frame checks initially rejected the new reports on
[PC](first.json) and [USB](usb.json). After reviewing the frames,
the two distinct pixel hashes were pinned. An intermediate [build](trial.gz)
failed when a backend check was inserted before declaration. The
corrected check runs after shutdown. Only the offline test and
documentation were added after live launch. The [reader test](component.gz)
requires the actual UART reports and rejects absent or changed handles,
malformed dimensions, incomplete output and duplicate reports.
[Host tests](host.gz) passed with 716 focused tests and 195 ignored.

## Reproduction

Use the runbook dependencies including the original GNU-EFI source
and [firmware pins](../../dec21/installer/firmware.sha256). Use private
scratch on Linux. No external disk path is accepted.

```sh
set -eu
umask 077
unset BOOT_KIT BOOT_KIT_SHA256 BOOT_KIT_EXPORT
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
timeout -k 20 360 make GUEST_OS=none qualification-efi-inventory
cargo test --locked --offline -p xtask --lib inventory_requires_console_witness
taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
```

Require passed, cleanup and a matching inventory.img hash in the printed
evidence directory. The program requests shutdown after 20 seconds.
Physical use remains deferred pending device-specific approval.
