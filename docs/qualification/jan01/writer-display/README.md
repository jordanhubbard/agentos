# Require a single terminal for diagnostic disk confirmation

[Acceptance](criteria.txt) · [Writer](../../../../tools/media-writer/) · [Hardware boundary](https://github.com/jordanhubbard/agentos/issues/468)

The [SDK assessment](../sdk-display/) prompted a separate check of
the existing C writer. It already restricts USB serial characters and
device paths, verifies the image digest and checks output errors.
The menu requires two terminal descriptors. A direct writer invocation
could still deliver the review to a regular file or another terminal.

## Reproduction and repair

On the [previous writer](base), the new QEMU fixture redirected stdout
to a guest file. PID 1 signalled the driver when the hidden prompt was
present. The driver answered through the serial console. The process
[exited zero](hidden-before.gz) and the [formerly blank virtual drive](hidden-digests)
matched the PC image. The new regression [failed as expected](before.gz).

After the review flush and input queue discard, the writer requires
successful Linux TIOCGDEV queries on both descriptors with equal device
numbers before printing the WRITE prompt. The descriptor comparison
handles console aliases. This checks routing at one point. It cannot
attest display visibility, rule out queued input arriving later, detect
a malicious administrator or prove the person read the warning.

The [hidden file](hidden.log.gz) and [separate virtual console](split.log.gz)
now produce a refusal and leave the USB disk unchanged. The
[ten scenarios](results.jsonl) include fixed, nonblank and wrong-size
drives, digest failure, cancellation, injected write failure and two
successful byte comparisons. The [archive test](archive.gz) also passed.

Use [SSH prerequisites](../../dec31/usb-ssh/), a private KVM lab and
the [small diagnostic pair](writer-inputs) for these tests. BOOT_RECEIPT
is the matching provision result. PAIR_INPUT contains arm/virtboot.bin.
No command below selects a host disk.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export MGMT_DEPS USB_KERNEL USB_MODULE BOOT_DISKS BOOT_RECEIPT PAIR_INPUT
    work=$(mktemp -d)
    make GUEST_OS=none test-media-writer test-writer-archive
    MGMT_RESULT="$work/ssh" make GUEST_OS=none test-management-usb
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test management

The [first SSH test](ssh-first.json) failed during cold rehearsal.
PAIR_INPUT incorrectly pointed at the disks without the Arm reader
firmware. With the matching reader, the [new run](ssh.json) passed
both writes through SSH PTYs, no-PTY and cancellation refusals, returned
byte checks and PC runtime SSH including revocation. The Arm firmware
reader checks files without executing the Pi payload. The separate
[compact keyboard installation](compact.json) also passed at the
[compact sizes](../paired-media-trace/).

## Standard-capacity keyboard kit

Use the [standalone rebuild procedure](../rebuilt-menu/) with its
8,000,000,000 and 16,000,000,000 byte provisioned targets, unset size
overrides and a fresh output directory. Follow the same build,
test-installer-local and installer-transfer commands. For the new
[source export](sources.sha256) run

    LOCAL_SOURCE_OUT="$work/src" make GUEST_OS=none export-local-installer-programs
    mkdir "$work/replay"
    tar xf "$work/src/setup-programs.tar" -C "$work/replay"
    make -C "$work/replay"
    for app in agentos-install agentos-write; do
        cmp "$work/replay/bin/$app" "$INSTALLER_OUT/rootfs/bin/$app"
    done

Both [rebuilt programs](rebuild.gz) matched the full setup tree.
The Linux x86-64 UEFI keyboard disk has no SSH enrollment. Keep it
and the source collection private. The development signing seed is
public. Neither the software checks nor the source archive establish
distribution clearance, physical boot, safe hardware reset, power-loss
durability, native isolation or a working installed cluster.

## Verify this transfer

The [keyboard run](keyboard.gz) took 199.91 seconds in QEMU with KVM,
UEFI, a read-only 128 MiB setup image and two disposable USB disks.
[PC review](confirm-pc99.png) · [Pi review](confirm-pi5b.png) ·
[PC verified](verified-pc99.png) · [Pi verified](verified-pi5b.png).
[Both disks](result.json) matched their full expected SHA-256 values
after shutdown. Each cancellation wrote zero bytes. The targets use
exact decimal capacities. Sparse virtual writes are not a measure of
physical performance.

For this specific private copy, set kit to its absolute path.
Use the digest in the [independent receipt](transfer.json). A fresh
build may have different partition identifiers. The compiled inventory
checks the original [manifest](media.json) and [components](embedded.sha256).

    set -eu
    umask 077
    unset PC99_BYTES PI5B_BYTES
    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    export TRANSFER_DIR="$kit/media"
    export TRANSFER_SHA256=c882f227b46063d55c3cb410bf6416755239153eabe55a5d3a57caf3e3e165f0
    work=$(mktemp -d)
    make GUEST_OS=none verify-installer-transfer
    TRANSFER_RAW="$work/installer.raw" make GUEST_OS=none unpack-installer-transfer
    cmp "$kit/installer.raw" "$work/installer.raw"
    MGMT_RESULT="$work/report" make GUEST_OS=none inventory-terminal-transfer
    cmp "$work/report/result.json" docs/qualification/jan01/writer-display/inventory.json
    INSTALLER_SOURCES="$kit/sources/ubuntu" MGMT_RESULT="$work/ubuntu" make GUEST_OS=none verify-installer-sources

[Verification](verify.gz) and [unpack](unpack.gz) passed for the private
copy. The [inventory](inventory.json) contained the same 642 paths as
the [prior inventory](../rebuilt-menu/inventory.json). Only [three
entries](changed-files) differed, the writer and its enclosing initrd
and EFI binary. Both payloads remained unchanged. The prior reader
[reproduced](old.gz) its archived inventory exactly. It [rejected the
new kit](wrong_previous.gz) and the new reader [rejected the old
kit](wrong_current.gz) with the expected manifest errors. The [Ubuntu
check](ubuntu.gz) passed. Final [host](finalhost.gz) and [management
tests](finalmgmt.gz) passed with 729 and 38 tests respectively,
205 and 59 ignored. The hardware gate remains open. No new seL4
image or operating system qualification is claimed.
