# Verify a private UEFI installer for the actual drive sizes

[Criteria](criteria.txt) · [Operator procedure](../usb-boot/) ·
[Network limits](../usb-realtek/) · [Trust](../../../TCB.md) · [#468](https://github.com/jordanhubbard/agentos/issues/468)

A nominal USB capacity is insufficient. Build the diagnostic pair with
the exact two byte counts from the approved inventory. Both must be
multiples of 512. The PC minimum is 66 MiB, the Pi minimum 96 MiB and
the maximum is 128 GiB each. A different PC capacity changes where
the backup GPT belongs. Never round a capacity or resize the disk
after verification. Use the menu to rebuild both archives instead.

The x86 Linux service image runs the local menu and private SSH server.
It prepares a separate blank USB drive or a card in a USB reader.
Keep the image and key material private. Neither diagnostic target
contains the service image, a resident SSH server or cluster membership.
Physical writes still need device-specific authorization and recovery
planning. No physical device was attached to these tests.

## Repeat without hardware

Use the [compact source pair](../install-menu/), [UEFI lab](../usb-boot/)
and [network prerequisites](../usb-realtek/). Set PAIR_INPUT, MGMT_DEPS
and USB_MODULE to the absolute paths there. Include Rust, the xtask
dependencies, sfdisk, sgdisk, fsck.fat and private sparse scratch space.
The example capacities are synthetic test values with partial final MiB
extents. A fresh GPT can produce different hashes.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export PC99_BYTES=136315392 PI5B_BYTES=251659776
    printf '1\n%s\n%s\nBUILD\n' "$PC99_BYTES" "$PI5B_BYTES" | make GUEST_OS=none install-media

Set provision to the absolute evidence directory printed above.
Require passed=true in its result.json. Keep this trusted receipt separate.

    export BOOT_DISKS="$provision/boot-disks" BOOT_RECEIPT="$provision/result.json"
    work=$(mktemp -d)
    make GUEST_OS=none qualification-rehearse
    make GUEST_OS=none test-installer-rejections
    export INSTALLER_PRIVATE_EXPORT="$work/private"
    MGMT_RESULT="$work/matched" make GUEST_OS=none test-installer-usb
    (cd "$INSTALLER_PRIVATE_EXPORT" && sha256sum -c SHA256SUMS)
    unset INSTALLER_PRIVATE_EXPORT
    PC99_BYTES=136315904 MGMT_RESULT="$work/mismatch" make GUEST_OS=none test-installer-usb
    make GUEST_OS=none test-writer-archive
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host

The mismatch command must exit 2 with the specific PC capacity error.
Run the other commands independently and require success. Without
PC99_BYTES and PI5B_BYTES the QEMU test retains the 8000000000 and
16000000000 byte defaults. Supply both overrides together. The live
test creates only new virtual disks and checks actual lengths against
the receipt before launching QEMU. Large sizes require enough space
and time for complete writes and readbacks. Qualification at the
maximum size has not been attempted.

## Before packaging

On the parent revision changing only the PC receipt size to 8000000512
produced an [installer](before.gz) with a misleading [menu entry](before.info).
The existing runtime writer still required an exact-size disk.
The new build refuses that [one-sector discrepancy](wrong-size.gz)
before creating initrd. The installer-inputs suite reads one bounded
regular-file receipt and snapshots both archives with their exact lengths
and SHA-256 values. It verifies the snapshots that will enter the initrd.
It checks a single sized Zstd frame, the writer's 8 MiB window and
128 MiB nonzero extent limits, full decoded hashes, partition layout,
known FAT profiles and disk IDs. This is a consistency check against
trusted inputs. It cannot authenticate the source or prevent tampering
by the build account.

The packaging run reuses disk verification from rehearsal and leaves
the independent writer checks in place. A rejection may leave a private
partial output directory. Discard that build and use a fresh directory.
The separate QEMU admission menu still uses its own pinned raw inputs.

## Evidence

The fresh [provision receipt](provision.json) and separate [cold
rehearsal](cold.json) agree on both disk digests and IDs. The latter
booted the PC profile in QEMU and read the Pi payload without executing it.
The direct packaging tests also rejected a [wrong disk digest](wrong-hash-inputs.json),
[wrong Pi ID](wrong-id-inputs.json), [fractional size](fraction-inputs.json),
[two JSON documents](double-inputs.json) and [FIFO receipt](pipe-inputs.json).
The [automated refusal suite](reject.gz) includes corrupt archive
identity and invalid length. The [frame test](frame.gz) includes truncation,
unknown length and concatenated frames. The [C writer tests](writer.gz)
passed with the original disk safety checks.

First iterations [nonround](nonround/) and [full](full/) took the
emulated disk sizes from the verified receipt. The final regression
instead checks independently specified capacities. [Matched](matched/)
completed in 11.908 s including authentication, refusal of a wrong key,
cancellation, both writes and host checks. [Mismatched](mismatched/)
refused a one-sector larger PC virtual drive before QEMU startup.
The [admission workflow](admit/) also passed in 51.590 s including
the independent delayed Arm reply with default QEMU options. Earlier
[intermittent failures](../late-tx/) remain unresolved.

The [host suite](host2.gz) passed with 718 focused tests and 195 ignored.
[Management tests](unit2.gz) passed 18 with 22 ignored. Live tests are
separate invocations. No seL4 execution change or assurance claim follows.
Elapsed USB results measure the harness after image construction, not
isolated write throughput. Logs include terminal control sequences.

The [final full-size run](verified/result.json) checked the original
8 GB and 16 GB pair. [Input validation](verified-inputs.json) took
27.258 s. The pinned SSH menu was available 7.053 s after launch and
the USB scenario completed in 119.075 s. The private 128 MiB export
and host key matched the [test digests](verified/SHA256SUMS).
Those results use the explicit capacity logic with its default sizes.
Only the separately invoked rejection test was added afterward.
