# Firmware results without a UART

[Issue 439](https://github.com/jordanhubbard/agentos/issues/439) ·
[Acceptance](../../acceptance.md#diagnostic-writer-display-without-serial) ·
[Runbook](../../runbook.md#diagnostic-writer-without-serial) ·
[TCB](../../../TCB.md#offline-uefi-tools)

The previous writer shut down immediately after reporting the result.
The [EFI program](../../../../boards/installer/install.c) now clears
the console, prints the result with a shutdown notice and requests a
12-second hold. It takes no input. A display problem can still leave
the operator without a result.

The [QMP observer](../../../../xtask/src/qualification/provision/efi/monitor.rs)
compares complete 1920×1080 PPM captures against pins from a separately
reviewed small-disk trial. That trial used a single timed capture and
provides reference pixels only. The final harness checks two captures
and QEMU run state, then waits for shutdown and reads block counters.
No serial device was configured for either writer display case.
A match at both observations cannot exclude intervening changes.

| PC99 target | Status on Q35 OVMF | First match ms | Sample interval ms | Writes |
|---|---|---:|---:|---:|
| 101187072 B SATA | AOS transport refused | 1234 | 8007 | 0 |
| 101187072 B USB | AOS pc99 readback passed - persistence unverified | 2046 | 8008 | 1261 |
| 8000000000 B SATA | AOS transport refused | 1233 | 8008 | 0 |
| 8000000000 B USB | AOS pc99 readback passed - persistence unverified | 18871 | 8007 | 1261 |

Both enrolled SATA disks retained their initial hashes. Both USB
outputs matched the corresponding PC99 image hashes. The desktop
USB trial read 16005177856 bytes and wrote 5165056 bytes. The
[small](sized.jsonl) and [full](install.jsonl) display frames matched
each other byte for byte for each outcome. The separate [inventory
probe](inventory.jsonl) also passed both VGA samples with and without
a serial port. All timing is host elapsed time under TCG.

[Source overlay](final.sha256) on the second revision in
[versions](versions.txt) reproduces the local build over the earlier
checkout. The first revision identifies the development parent.
The TCB and acceptance documents were updated after staging the test
trees. Full captures, console logs and QMP events remain local in
_build/evidence under the respective trees in
/home/jkh/.cache/agentos/next.ftY9dNpZ/period/preflight.

| Test | Tree | Run |
|---|---|---|
| [Inventory](inventory.json) | v5 | rehearse-gIoYi2 |
| [Reduced](sized.json) | cancel | provision-bKOeGA |
| [Full](install.json) | gate | rehearse-OFMUtl |
| [Host checks](checks.txt) | tests | separate SATA regression included |

These are pre-OS results. The HP panel and firmware, physical USB
durability, Pi hardware, installed cluster operation and OS assurance
remain untested here. Keep automatic writers off physical machines.

## Handoff

The inventory, reduced and full runs took 70.023, 506.264 and
732.200 seconds respectively. All three guardians removed scratch
and reported zero remaining children. The preliminary capture wrapper
exited 143. Its existing worker completed independently and recorded
a passing result in busy/_build/evidence/provision-gIpMVD.
Only the final runs count toward acceptance.

The private QEMU package on madmax is under
_build/evidence/uefi-display-OFMUtl. Use that directory as lab and
this receipt directory as proof for the package checksum step in
the [USB procedure](../../runbook.md#usb-only-uefi-diagnostic-writer).
Both compressed images matched their raw exports after decompression.
The [inventory](inventory-loaders.sha256), [reduced](sized-loaders.sha256)
and [full](install-loaders.sha256) extracted binaries matched their
build events. The writer loaders differed from the private PCI fixture.
Both firmware architectures produced the same 16 GB Pi diagnostic
digest. The Pi reader checks payload bytes without executing them.
See [package checksums](media.sha256) and [restrictions](USAGE.txt).
