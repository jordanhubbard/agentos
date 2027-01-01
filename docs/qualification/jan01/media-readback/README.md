# Reopen installation media after the writer exits

[Operator procedure](OPERATOR.md) · [Private kit guide](START.md) · [Criteria](criteria.txt) · [Starting revision](base) · [Versions](versions) · [Inputs](inputs) · [Hardware gate](https://github.com/jordanhubbard/agentos/issues/468)

The Linux verifier reuses the [writer's](../../../../tools/media-writer/writer.c)
USB, serial, sequence and geometry checks. The AOS_READBACK build excludes
the writing path. It opens one named device read-only with O_EXCL and
O_NOFOLLOW. It rechecks device identity and sequence after hashing the
full capacity. Trust the workstation, its kernel, sysfs, USB adapter,
stable media and the independently authenticated role-specific pins.
An exclusive open cannot guarantee freedom from every concurrent writer.
A new kernel can allocate the same sequence number as a previous kernel.

## Small writer regression

The [first](writer.gz) and [final](writer2.gz) runs each passed all
[17 cases](small/results.jsonl). Ten writer cases include cancellation,
invisible or split prompts and injected I/O failure. The two successful
writes were compared to source. Fresh Linux KVM guests received those
files through read-only QEMU USB storage. Both verified. Five more boots
rejected a different USB serial, stale sequence, wrong capacity, fixed
disk and altered final byte. Host hashes stayed unchanged across every
readback. The final test init also supports the two-step inspection below.
The shared test init prints writer-exit for either executable.

## Private fitted kit

[Package replay](package.gz) copied only reviewed files including four
transfer members from the [keyboard kit](../fitted-transfer/). A sentinel
operator file beside those members stayed out of the archive. The new
[archive hash](kit.sha256) matched the independently assembled copy.
A [damaged stream](reject.gz) and [FIFO manifest](fifo.gz) both stopped
before tar creation. Use a stable trusted private directory throughout
export. The Make file checks do not protect against concurrent replacement.
The [15 member hashes](contents.txt) and [receiver](receive.gz) passed
after fresh extraction. No enrollment, credentials or physical write.
Public redistribution of bundled third-party components remains unapproved.

The [standalone build](standalone.gz) from [updated sources](programs.sha256)
matched all three [program pins](../../../../boards/installer/local-rebuild.sha256).
The original installed writer remained byte-identical. The verifier stays
on the workstation. [Archive tests](archive.gz) and [host tests](hostfinal.gz)
passed including 744 xtask tests with 210 ignored.

## Reproduce

Use the Linux KVM [writer prerequisites](../writer-display/) and pinned
inputs. For the full test supply TRANSFER_DIR as an absolute private path
to the fitted keyboard transfer identified by [these hashes](SHA256SUMS).
Use fresh scratch with space for the expanded disks. The exact export
checks compiler and path dependent executable identities. A different
build needs a separate review. Discard outputs of failed commands.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export USB_KERNEL USB_MODULE BOOT_DISKS TRANSFER_DIR
    make GUEST_OS=none test-media-writer test-writer-archive
    make GUEST_OS=none test-fitted-readback
    work=$(mktemp -d)
    PRIVATE_OUT="$work/kit" make GUEST_OS=none export-fitted-readback
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Full-size read-only boots

[All four checks](full/results.jsonl) passed. Each VM booted an independent
Linux test initrd and ran inspection then verification. The virtual disk
was a fresh extraction from the private transfer. These tests do not boot
the payload itself or reproduce a physical power cycle.

| Raw role | Bytes | Result |
|---|---:|---|
| [Keyboard setup](full/setup.log.gz) | 8000000000 | matched setup |
| [PC99](full/pc99.log.gz) | 8000000000 | matched PC |
| [Pi 5B](full/pi5b.log.gz) | 16000000000 | matched Pi |
| [Setup checked as PC99](full/swapped.log.gz) | 8000000000 | inspection passed, digest rejected |
