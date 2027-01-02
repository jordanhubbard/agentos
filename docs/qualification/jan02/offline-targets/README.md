# Recheck the disks made by the offline keyboard installer

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.md) · [Base](base) · [Versions](../offline-boot/versions)

Start with the private [verified receiver](../offline-boot/), Linux x86-64
KVM, QEMU system emulators for x86-64 and AArch64, the PC firmware,
GPT and FAT tools and the [Arm virt U-Boot reader](../../jan01/keyboard-readback/OPERATOR.md).
Use the reader with SHA-256
`9bd7009d0aa66278126cf2de4b3656804e7eb4356de0cc97ac1fb6f708168e3e`.
Keep the kit and firmware private. The QEMU disks are disposable files.

    umask 077
    export RECEIVED=/absolute/path/to/checked/receiver
    export PI_READER=/absolute/path/to/virtboot/u-boot.bin
    export MGMT_RESULT="$(mktemp -d)/results"
    make GUEST_OS=none test-installer-offline-targets

The [90.03 second test](full-offline.gz) stages and verifies the actual
receiver output. The [keyboard result](full-offline-keyboard.json)
records cancellation, writes and readback. The [overall result](full-offline.json)
requires the subsequent target checks and scratch cleanup. Both the
offline and transfer paths now use [the same function](../../../../xtask/tests/management/local.rs)
to hold the two new USB files, check their identities and hashes before
and after the target runs and issue the final receipt.

The [events](events.jsonl.gz) include two PC boots under TCG with the
EPYC-Milan-v2 CPU model. The [port](desktop-port.ppm.gz) and
[USB](desktop-usb.ppm.gz) displays passed the Full HD marker check.
The USB run also checked 64 MiB each of unchanged SATA and NVMe test
storage. See the [serial record](desktop-port.serial.gz) and TCG feature
warnings for [port](desktop-port.log.gz) and [USB](desktop-usb.log.gz).
[Arm virt U-Boot](pi-reader.log.gz) read and hashed the 2,825,196-byte
Pi payload without executing it. None of this qualifies HP firmware,
Ryzen CPU behavior, Pi startup or physical USB, DMA or SSH access.

## Fault and regression checks

Replace byte 10 with ASCII X in a private copy of the reader. Repeat with
that PI_READER and a fresh output path. The [keyboard writes](wrong-reader-keyboard.json)
passed. The [overall test](wrong-reader.json) rejected the reader with
[Make exit 2](wrong-reader.rc) before either target launched. The original
[affinity requests](affinity.txt) selected CPUs outside this host's 0–31
range and did not run tests. The repeats used 8–15, 16–23 and 24–31.

Run test-installer-offline with the same receiver and a fresh output.
For test-installer-written-targets, also set the following and use
another output directory.

    export TRANSFER_DIR="$RECEIVED/client/transfer"
    export TRANSFER_SHA256=f6ce045c4314b2239b22e0f60ab61ea59cc1f0e3d573ff0af04fb3623dd76a45
    export PC99_BYTES=136315904 PI5B_BYTES=251660288

The [management tests](target-management.gz) passed 98 with 134 ignored.
The [host tests](target-host.gz) passed 774 focused cases with 224 ignored.

The [keyboard-only regression](keyboard-repeat.gz) passed. The original
transfer run [before](original-targets.gz) and [after](transfer-repeat.gz)
the helper extraction passed. Their top-level results and the new offline
result compared byte for byte, including both disk IDs, boot modes, Pi
hash and scratch cleanup. These comparisons exclude timing and logs.

## Private delivery rehearsal

At f52c464efed04d424e92ec0c13fd6e576fed5fa3 the [trial instructions](START.md)
ran from a new private extraction of the [listed inputs](trial.sha256).
The operator must authenticate that list independently. Its SHA-256 was
`504323268753d433107f9cc12fc8fb0fcd49f8ef06894928fceea078d7f6f136`.
The [receiver check](private-check.gz) and [85.95 second run](private-boot.gz)
passed. The result matched full-offline.json byte for byte. These files
document the trial. The private archive and reader are separate inputs.

## Integration gate

The [gate](gate.gz) ran on a separate frozen checkout of
dfbd9de65c4b3bff250693259ea410e8f5a4c8f1 with pinned vendor submodules,
the Microkit 2.3.1 agentOS e60776ac CR2 four-board SDK, offline Cargo
and a staged [guest cache](guest-inputs.sha256). Cached inputs include
unused guest files. No FreeBSD session claim follows. Run
`timeout -k 30 5400 taskset -c 0-7 make gate` on that configured Linux
builder. Make [returned 0](gate.rc) with 47 board PASS records and
774 focused host tests passed, 224 ignored. The final [VNET receipt](vnet.json)
binds all 13 networking checks to that clean commit. The later installer
test code and its Make targets were tested separately above. This is
not an exact-revision release receipt.
