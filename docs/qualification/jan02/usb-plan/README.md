# Measure media before building an installer

[Operator guide](OPERATOR.md) · [Acceptance criteria](criteria.txt) ·
[Parent](base) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

A fitted setup disk needs the three exact byte counts before the first
build. The booted installer already has a USB inventory. This pre-build
tool runs on the trusted preparation host without an installer or
checkout. It takes only three explicitly named disks in menu order.
The [planner](../../../../xtask/src/bin/agentos-media-plan.rs) validates
paths before any device query and reads Linux diskseq and 512-byte
sector counts from sysfs. The same role minima and capacity limits apply
in the [build menu](../../../../xtask/src/qualification/install_menu.rs).

The sibling agentos-readback --inspect rechecks size and sequence on
the opened read-only descriptor, checks sector size, removable status and
USB ancestry and returns the serial. The planner requires the exact
reply for each disk, rejects repeated identities and repeats the scan.
It emits one JSON document only after every observation agrees. Two
observations are not an atomic snapshot. Neither the planner nor its
helper tests for blankness or authorizes a write. The trusted host and
both binaries are prerequisites. Real hardware and actual card swaps
are outside this evidence.

## Reproduce

Use the [matching kernel and USB module](../../jan01/media-readback/inputs)
and the [compact keyboard prerequisites](../../jan01/keyboard-menu/).
Use trusted local paths for USB_KERNEL and USB_MODULE, Linux x86-64
with KVM, GNU tools, jq, OpenSSL, zstd, cpio and offline Rust dependencies.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
work=$(mktemp -d)
make GUEST_OS=none export-media-plan PRIVATE_OUT="$work/tools"
taskset -c 8-15 make GUEST_OS=none test-media-plan-usb
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$work/host"
```

The test attaches three file-backed USB drives to each of six QEMU boots.
Their contents are nonblank. The planner receives sdc, sda and sdb in
that order. The test checks the role paths independently of the byte
counts by serial so it does not assume enumeration order. It compares
each backing file to its preboot SHA-256, requires a single JSON plan
for distinct and equal capacities, and requires no plan plus a specific
error for each refusal. The test initrd contains no writer executable.
The host suite includes argument, parser and rescan tests. Only those
unit tests inject observation changes. The QEMU tests use actual Linux
USB inspection through devtmpfs, sysfs and the sibling executable.

## Validation

The [first harness run](usb.gz) tried to copy ldd file headings as
libraries and failed before boot. The [next run](second.gz) returned
a valid guest plan but passed an incomplete filter to jq. Excluding
heading lines and using one Make variable for the complete filter fixed
these checks. The [third run](third/results.jsonl) and
[final run](final-usb/results.jsonl) both passed all six boots.
The [exported binaries](SHA256SUMS) matched both successful initrds byte
for byte. A [repeat export](repeat-export.gz) to the same directory was
refused. The original manifest still verified.

The [host suite](final-host.gz) passed all three planner tests and
761 focused xtask tests with 218 ignored. The [writer regression](writer/results.jsonl)
passed 18 scenarios using the small inputs from the writer lab.
The [planner initrd](../../../../tools/media-writer/test-init.c) uses
a separate boot argument to select the inventory exercise.

## From virtual disks to the build menu

The [inventory](plan.json) came from the third run's distinct case.
The following command is specific to the disposable test inputs. It
uses the existing keyboard menu's build confirmation to create regular
files and launch QEMU tests. It does not name or write host disks.

```sh
e=docs/qualification/jan02/usb-plan
jq -r '3,.pc99.bytes,.pi5b.bytes,.setup.bytes,"BUILD"' "$e/plan.json" | cmp - "$e/answers"
/usr/bin/timeout -k 15 800 taskset -c 0-7 make GUEST_OS=none install-media <"$e/answers"
```

The [menu result](menu.json) matches the USB inventory. Its setup size is
251660288 bytes, PC size 201327104 and Pi size 136315904. Both the
[base](keyboard.json) and [fitted](fit.json) keyboard sessions recorded
zero bytes written on both cancellations. The [recipient run](written.json)
verified the selected transfer, both PC boot paths and Pi readback. The
Pi payload was not executed. No enrolled images or SSH keys are included.

For a separate receiver check we built agentos-media with
`make GUEST_OS=none media-unpack test-media-unpack` (two tests passed),
copied only the selected four transfer files and [unpacked](unpack.jsonl)
each role into a new private regular file. Each SHA-256 matched written.json.
The setup file also matched installer-fitted.raw byte for byte. The
[final copy](qemu.sha256) passed [standalone verification](verified.json)
after relocation. Authenticate the manifest independently.

    pin=$(jq -er '.transfer.manifest_sha256' "$e/menu.json")
    _build/tools/agentos-media --setup-bytes 251660288 verify "$TRANSFER_DIR" "$pin" 201327104 136315904

These capacities are synthetic. The QEMU images and private transfer are
not public release assets or hardware installation candidates.
