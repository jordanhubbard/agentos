# Protect raw installation bytes across operator review

[Criteria](criteria.txt) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Writer](../../../../tools/media-writer/writer.c) · [QEMU fault](../../../../tools/media-writer/test-init.c)

A regular file can be edited through a second descriptor while the
operator is deciding. The previous writer checked the full digest, then
reread the header and body. Its pre-header readback could catch an altered
body only after the bytes had reached the disk.

The test boots a Linux initrd in QEMU x86-64 KVM with no NIC. Only a
new private scratch image is exposed as writable USB storage. PID 1
observes the writer holding /dev/sda through guest procfs, then flips
the byte at offset 4096 of /raw in guest RAM. The host sends the correct
serial confirmation only after both the prompt and mutation receipt.

| Evidence | Result |
|---|---|
| [Before](before.gz) · [disk](before.txt) | Writer rejected the digest at readback. The virtual disk contained ff at 4096. The new regression [failed](baseline.gz) with Make exit 2. |
| [After](after.gz) · [disk](after.txt) | Writer rejected the first extent before submitting it. The complete disk matched its original all-zero SHA-256. |

The writer saves the header and per-MiB SHA-256 values from the same
buffers as the initial trusted whole-file hash. It rechecks every raw
buffer, including zero extents, then submits only bytes from that buffer.
At 128 GiB the index holds 131072 digests (4 MiB). Compressed input
already has a sealed descriptor and needs no index. Both paths withhold
the first 4096 bytes until the body has been flushed and checked.

A change in a later extent can leave earlier verified data on the disk.
The [component test](../../../../tools/media-writer/test-archive.c)
checks that behavior at the first sparse MiB and short final sector,
also exercises the header and first body byte, and verifies a fresh
copy after restoring the input. There is no rollback, protection against
a hostile administrator, or claim about physical media durability.
Use the [recovery procedure](../../../../tools/media-writer/).

## Repeat

Use [these prerequisites](../writer-display/) with the [small disks](inputs),
matching BOOT_RECEIPT, [tool versions](versions), KVM and private scratch.
For the regression baseline use these tests and the writer from the
first commit ID listed in versions in a separate disposable checkout.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export USB_KERNEL USB_MODULE BOOT_DISKS BOOT_RECEIPT PAIR_INPUT MGMT_DEPS
    work=$(mktemp -d)
    make GUEST_OS=none test-media-writer test-writer-archive
    clang -O2 -g -fno-omit-frame-pointer -fsanitize=address,undefined -Wall -Wextra -Werror -UNDEBUG tools/media-writer/test-archive.c -o "$work/test" -lcrypto -lzstd
    /usr/bin/timeout -k 3 45 "$work/test"
    MGMT_RESULT="$work/ssh" make GUEST_OS=none test-management-usb
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test management

[Clang](sanitized.gz) could not infer that the failed ioctl chain exits
before the read-only flag is used. Initializing it to read-only cleared
the warning. [ASan and UBSan](sanitized2.gz) then passed. The [final
QEMU run](final.gz) passed all [18 scenarios](results.jsonl), including
11 writer and seven readback checks. The [host suite](host2.gz) passed
745 focused tests with 212 ignored. The [management suite](management.gz)
passed 44 with 68 ignored. Its live tests are run separately.

## Installer regressions and private media

The [first SSH run](ssh.json) used the initial change before the Clang
cleanup. The [repeat](ssh2.json) passed on the final source for both
diagnostic images, including no-PTY refusal, cancellation, partial and
repeated requests, returned byte comparison and PC runtime revocation.
It exercises the separate management environment.

For keyboard installation use the [compact setup procedure](../paired-media-trace/)
with BOOT_DISKS and BOOT_RECEIPT for the 136315392 and 251659776 byte
targets. Recheck their hashes against [the test](keyboard.json) before
building. With a fresh private work directory:

    export PC99_BYTES=136315392 PI5B_BYTES=251659776
    export PC99_SHA256=$(jq -er .evidence.pc99.sha256 "$BOOT_RECEIPT")
    export PI5B_SHA256=$(jq -er .evidence.pi5b.sha256 "$BOOT_RECEIPT")
    unset MGMT_PUB INSTALLER_PRIVATE_EXPORT USB_ADMISSION_INPUT PC99_ADMIT_DISK
    export INSTALLER_OUT="$work/setup" MGMT_RESULT="$work/keyboard"
    make GUEST_OS=none installer-usb-local
    export INSTALLER_SHA256=$(head -c64 "$INSTALLER_OUT/SHA256SUMS")
    make GUEST_OS=none test-installer-local
    make GUEST_OS=none installer-transfer

The [rebuilt setup](build.gz) booted in QEMU. [Keyboard installation](keyboard.gz)
cancelled both boards with zero writes and verified both completed disks.
The [kit receipt](kit.json) identifies a private [transfer manifest](media.json).
Use the [transfer procedure](../usb-transfer/) with those exact byte counts.
The [first verification](verify.gz) inherited different capacities
136315904 and 251660288 and correctly rejected the PC target. With the
intended sizes the [copied transfer verified](verify2.gz) and [unpacked](unpack.gz).
The setup [matched](match) the tested image byte for byte.

The x86-64 UEFI keyboard installer has no SSH enrollment. Diagnostic
target media and all test capacities are for this lab only. The Pi
payload was written and compared, not executed on a Pi. No physical
disk, release upload, physical SSH, cluster installation, isolation or
post-power-loss test is part of this result.
