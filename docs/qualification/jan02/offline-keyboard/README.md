# Offline preparation and keyboard installation in QEMU

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Host](versions) · [AgentOS checkout](base) ·
[External revision](REVISION) · [Private artifact pins](SHA256SUMS)

The external agentos-prep bundle includes the offline-package and
offline-check targets. Use [the private instructions](OFFLINE.md).
The setup VM has no physical drives, networking or SSH enrollment.
Only the hosted client is rebuilt. The decoder, x86 setup and both target
payloads come from the [source keyboard kit](../source-keyboard/).
Treat the archive as executable code and verify its independently
authenticated digest before unpacking.

The [first](second-a.gz) and [second](second-b.gz) assemblies and
a [new clone of the saved bundle](repeat.gz) produced byte-identical
keyboard-offline.tar.gz files. Both [receiver A](second-check-a.gz)
and [receiver B](second-check-b.gz) rebuilt the native decoder profile
from locked vendored crates in new directories with empty Cargo homes.
Cargo offline mode was set. There was no network namespace isolation
for the build. Each PTY check passed. The executable and three extracted
files compared equal across roots. The expected client SHA-256 was
77dd1fc049774506382e777f1a8d43cfb1502db370e8ee9f8e3e30abbc652819.

An [initial check](first-check-a.gz) caught a [cancelled menu](initial-cancellation.txt)
when the host timeout wrapper consumed piped input. The updated recipe
uses /usr/bin/timeout. Negative tests used fresh private copies.
Append one byte to the [input tar](input-denied.gz) before packaging
or a newline to the [decoder](decoder-denied.gz), [SDK base.cpp](sdk-denied.gz)
or [crates/serde_json/src/lib.rs](crate-denied.gz) before offline-check.
Each returned Make exit 2 before publishing the archive or extracting images.

## Boot the exact received disk

For the original offline diagnostic receiver, use the [single-command
test](../offline-boot/) to verify the transfer, all three raw disks and
both writes. The following manual procedure records the earlier run.

Use [these image pins](source-media.json) independently of the client.
Set RECEIVED to the absolute receiver directory. The offsets below apply
only to this exact pinned setup build. Extract the EFI executable and
initrd from the received disk so the existing test can compare them
and verify the initrd inventory. Run from this agentOS checkout on a
trusted Linux KVM host with the [management prerequisites](../source-keyboard/),
mtools, GNU dd and cpio.

    set -eu
    umask 077
    export INSTALLER_OUT="$(mktemp -d)"
    export MGMT_RESULT="$INSTALLER_OUT/results"
    pin=docs/qualification/jan02/offline-keyboard/source-media.json
    export INSTALLER_SHA256=$(jq -er '.media[0].sha256' "$pin")
    export PC99_SHA256=$(jq -er '.media[1].sha256' "$pin") PC99_BYTES=136315904
    export PI5B_SHA256=$(jq -er '.media[2].sha256' "$pin") PI5B_BYTES=251660288
    cp "$RECEIVED/extracted/setup.raw" "$INSTALLER_OUT/installer.raw"
    (
        cd "$INSTALLER_OUT"
        echo "$INSTALLER_SHA256  installer.raw" | sha256sum -c -
        mcopy -i installer.raw@@1048576 ::EFI/BOOT/BOOTX64.EFI BOOTX64.EFI
        dd if=BOOTX64.EFI of=initrd bs=1M skip=21608560 count=18916352 iflag=skip_bytes,count_bytes status=none
    )
    /usr/bin/timeout -k 15 300 taskset -c 0-15 make GUEST_OS=none test-installer-local

Changing byte 30000000 to ASCII X in another staging copy after EFI
extraction [failed preflight](boot-bad.gz) with exit 2 before QEMU.

The [keyboard run](boot-valid.gz) took 65.39 seconds in the test
binary. See the [menu](menu.png), [inventory](inventory.png),
[PC confirmation](confirm-pc99.png), [Pi confirmation](confirm-pi5b.png)
and [result](result.json). Both cancellations left write counters at
zero. After confirmation and shutdown both entire virtual disk hashes
matched. QEMU write counters cover the bytes actually written to the
initially blank disks. The [existing external suite](repeat-host.gz)
also passed from the saved bundle against the older keyboard fixture.
No installed OS boot, SSH, Pi execution or physical acceptance follows.
