# Local PC diagnostic startup without COM1

[Criteria](criteria.txt) · [Base](base) · [Firmware](../../../../boards/installer/consent.c) · [Test](../../../../xtask/tests/management/consent.rs) · [Trust boundary](../../../TCB.md#optional-pc-firmware-consent)

This opt-in 66 MiB lab disk boots a UEFI wrapper with one embedded
[PC diagnostic](../../../../boards/installer/pc-rebuild.mk). On an
isolated console wait for the armed line, release F10 and then press F6.
The firmware must observe both scan codes within one 12-second window.
An input error, wrong key, timeout or failure to load the payload leads
to a shutdown request. If reset returns, the wrapper parks. The firmware
may choose other boot options if it never enters the wrapper.

The two keys express local intent only. Someone controlling a keyboard,
firmware console or QEMU monitor can enter them. No USB identity check,
authenticated management grant, workload selector or replay protection
is present. The pinned payload has PC99_ADMIT=0. The ordinary diagnostic
and the [COM1 remote profile](../../dec31/pc-admission/) remain unchanged.
Keep this image separate from the installation menu and cluster inputs.

## Reproduce

Use the [tool versions](versions), [firmware pins](../../dec21/installer/firmware.sha256),
the trusted compact [source disk](../../jan01/usb-pcbuild/) and GNU EFI
4.0.0 headers. Paths must be private, trusted local files. The two
outputs must be new. The test uses fresh files only. Never use devices.

    set -eu
    umask 077
    work=$(mktemp -d /var/tmp/pc-consent.XXXXXXXX)
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export PC_REBUILT=/absolute/path/to/agentos-pc99.raw
    export GNU_EFI_SOURCE=/absolute/path/to/gnu-efi_4.0.0.orig.tar.gz
    export MGMT_DEPS=/absolute/path/to/dep
    export CONSENT_OUT="$work/boot" MGMT_RESULT="$work/results"
    taskset -c 8,10,12,14 make GUEST_OS=none test-pc-consent
    MGMT_RESULT="$work/stock" make GUEST_OS=none test-rebuilt-pc-usb
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$work/host"

For the image alone use pc-consent-image with a fresh CONSENT_OUT.
The builder verifies the staged disk, EFI application and headers. It
recreates the FAT with just the wrapper as the boot application, compares
the extracted bytes and checks [both output hashes](../../../../boards/installer/consent.sha256)
before publication. The original diagnostic is embedded and recoverable.
Neither the pins nor the firmware key check establishes Secure Boot.
Different compiler or packaging bytes need independent review.

## Evidence

The first build [failed](build.gz) on the GNU EFI input protocol type.
Using EFI_SIMPLE_TEXT_IN_PROTOCOL resolved it. A changed disk [failed
its pin](reject.log.gz) and [reuse of an output directory](existing.log.gz)
also failed. Both returned Make status 2. [Stock](stock.json) retained
its pre-existing full-screen SHA-256. The [direct run](direct.json)
booted six fresh copies before adding installation. The [first installed
run](installed.json) used one EFI writer and six boots on one target.
The [checked rebuild](checked.log.gz) added explicit output pins and
matched that disk byte for byte.

The installer runs in QEMU with a freshly tagged blank file and is
removed after shutdown and full readback. Every target boot opens a
hard link to that single disk read-only under fresh OVMF variables.
The harness checks the held inode and SHA-256 before and after each boot.
The target uses q35 TCG, EPYC-Milan-v2, USB keyboard and storage on xHCI,
no NIC, no serial port and no i8042. QEMU reports unsupported CPU features.
These are virtual machine results only. A real Ryzen desktop, its firmware,
display, USB behavior and power-loss durability remain unqualified.

The bootloader still reports the missing serial port. The success check
samples the existing green and white 512 by 16 marker at 1920 by 1080.
In the pinned survivor profile the [report, slot deletion, fault and
survivor checks](../../../../kernel/agentos-root-task/src/main.c#L6336-L6398)
precede the [marker](../../../../kernel/agentos-root-task/src/main.c#L6718).
This depends on the trusted build and display. The test cannot establish
the authenticity of a screen, inspect every instruction or prove
isolation. No seL4 proof coverage is inferred.

## Installed timing repeat

[Final test](timed.log.gz) · [Measurements](result.json) · [Launch](first.launch) · [CPU warnings](consent.qemu) · [Writer](installer.launch)

| Keys | First delay | Display after armed sample | Observation |
|---|---:|---:|---|
| F10 F6 | 0 | 3604 ms | marker |
| F6 | 0 | 470 ms | refused |
| F10 F10 | 0 | 750 ms | refused |
| F10 only | 6000 ms | 12010 ms | refused |
| None | — | 12150 ms | refused |
| F10 F6 | 0 | 3203 ms | marker |

These are host observations including scheduling and screen polling.
Delaying the first key still produced refusal inside the original
10–16 s observation window. Wrong sequences had to fail within 5 s.
Each refusal also required successful QEMU exit. The test does not
distinguish a poweroff from reboot under -no-reboot. The two grants
required a live VM at the marker. Each trial used the same installed
inode. All six [armed](armed.ppm.gz) frames matched one digest, as
did both [markers](marker.ppm.gz) and all four [refusals](refused.ppm.gz)
within their groups. The compressed PPMs retain one sample per digest.

[Host](final-host.gz) passed with 767 xtask tests and 219 ignored.
[Management](final-management.gz) passed 87 with 111 ignored.
Earlier host and management receipts cover the direct and first
installed runs. An initial fixture-only header type error and the
negative builds remain in this directory.

## Fit one regular file to a reviewed PC capacity

[Additional criteria](fit-criteria.txt) · [Shared GPT and ESP checks](../../../../xtask/tests/management/fit_setup.rs)

Set CONSENT_OUT to the directory of the pinned 66 MiB disk from above.
Choose a private absolute parent on the filesystem containing /var/tmp
for TRANSFER_RAW. The lab hard-links the candidate into each fresh VM
directory. The output may not exist. Never supply a device. Example
for a simulated 8,000,000,000-byte target with 512-byte sectors:

    export PC99_BYTES=8000000000
    export TRANSFER_RAW="$work/desktop.raw"
    export MGMT_RESULT="$work/fitted"
    make GUEST_OS=none test-fitted-partitions
    taskset -c 8,10,12,14 make GUEST_OS=none fit-pc-consent
    sha256sum "$TRANSFER_RAW"
    jq -er .sha256 "$MGMT_RESULT/result.json"

The fitter creates new GPTs with fresh identifiers and copies just the
64 MiB EFI partition at offset 1 MiB. It verifies the layout, compares
all partition bytes and boots the same read-only candidate twice before
no-clobber publication. Use the new receipt for each invocation. The
file hash changes with the GPT IDs. A published file alone is insufficient
after an error. Require a successful result and full digest match.

| Bytes | Wrong key to refusal | F10 F6 to marker | Layout |
|---|---:|---:|---|
| [136315392](fit136315392.json) | 472 ms | 4448 ms | [GPT](136315392.layout.json) |
| [8000000000](fit8000000000.json) | 471 ms | 3388 ms | [GPT](8000000000.layout.json) |

Times start at the armed screen. After both runs, sgdisk -v and sfdisk
--json checked the published files. cmp -i 1048576:1048576 -n 67108864
matched each against the base. The full file digests matched each
receipt. The [private 8 GB copy](private.sha256) used zstd -3
--single-thread --check and the decompressed stream hashed to
285474394906fa6e067a0d8144a74b330107c170d733085b6b7042189a509489.
No image or signing key is published here.

[Partition tests](parts.log.gz) challenged both the original 126 MiB
setup partition and the PC partition. Each rejected the other layout,
the final byte mutation and a damaged backup GPT. The old backup
header location was zero. An [unaligned size](invalid-fit.log.gz)
and [occupied destination](existing-fit.log.gz) returned Make 2.
The first [station regression](station.log.gz) used the wrong scratch
directory and failed before launch with missing enrollment pins.
With [the enrolled station inputs](../no-com-enrollment/) restored, the
[portable USB job](station2.log.gz) passed on the fitted SSH setup disk.
A [fresh six-boot installation](final-pc.json) passed with the shared
disk checks. [Host](fit-host.gz) passed 767 xtask tests with 219 ignored.
[Management](fit-management.gz) passed 87 with 113 ignored.

The [separate SSH display test](OBSERVER.md) observes both the armed
screen and the marker through a dedicated management VM.

## Regression gate

The [first run](gate-failed.gz) ended with [Make exit 2](first-gate.rc).
I committed the observer work during the two-guest proof and its final
source identity check refused the change. Keep the checkout fixed for
the entire gate, including documentation commits.

On clean source 75be0e21772c3a7b858a2f35f91b2d6b7f81e62e the
[repeat](gate-frozen.gz) ran `timeout -k 30 5400 taskset -c 0-7 make gate`
with [exit 0](frozen.rc), 767 xtask host tests passed, 219 ignored and
47 board PASS records. The [two-guest receipt](gate-vnet.json) binds
routing, isolation and restart reconciliation to that clean commit.
The gate covers baseline regressions. The separate tests above exercise
the opt-in firmware path. Neither establishes physical HP or Pi operation.
