# Source-built USB writer for both private keyboard profiles

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Parent](base) · [Tools](../repeat-media/versions)

Use the source profile for new disposable QEMU pair installations.
The old display kits preserve the writer from the original admission
installer. Rebuilding writer.c at 697e2b07d with its original basename
and the flags from tools/management/Makefile reproduces that older
[writer hash](writer.sha256). It predates [review terminal checks](../../jan01/writer-display/)
and [raw input checks](../../jan01/writer-source/). The raw mutation
scenario exercises raw writing separately. The menu selects compressed
images. A terminal check cannot attest that somebody saw the warning.

The external agentos-prep [builder](builder) invokes the agentOS
management image target for usb-admission-local or usb-local, using
the pinned board payloads, OS dependencies and Linux modules. See
boot/SOURCE.md in its private bundle. No previous setup disk is
required. The diagnostic disk retained its prior digest. Comparing
the pair staging trees with the [prior edition](../repeat-media/)
found one changed regular file, bin/agentos-write. Its digest matches
the tested executable in both profiles. [Build 3](pair-src3.gz)
and [build 4](pair-src4.gz) checked the final disk before publication
and matched the [first](kit3.log) and [second](kit4.log) package
comparison shown here. The runtime managers remain separate Linux
VMs. Setup has no SSH. Never attach physical drives to these VMs.

## Repeat

Use the [previous operator prerequisites](../repeat-media/) on a
trusted KVM host with fresh private PAIR_STATE, no physical devices
and the independent [package pin](kit3.log). Authenticate and unpack
the new pair-console.tar.gz into an empty directory, compare SHA256SUMS
to [kit.sha256](kit.sha256), verify the files and follow OPERATOR.md.
The recorded affinity was CPUs 0–15 on an i9-14900KF.

    set -eu
    export QEMU_PAIR_MEDIA="$kit/media"
    for t in install-qemu-pair-source check-qemu-pair boot-qemu-pair check-qemu-pair
    do
        taskset -c 0-15 make GUEST_OS=none "$t"
    done

Preserve failures and never reuse an incomplete state. See the
[initial refusal procedure](../first-arm-refusal/). Earlier affinity
misses remain relevant. The [keyboard](keyboard.json) cancelled both
selections with zero bytes written before successful writes. The
[installation](install.json), [saved boot](boot.json) and both
preflights [passed](run.rc). The [receipts](receipts.json) show
32 PC calls each and Arm progress 670 → 10477 and 426 → 10410.
The [run log](run.gz) includes expected refusals.

For the [four-profile matrix](profiles.gz) set QEMU_PAIR_ORIGINAL,
QEMU_PAIR_MEDIA, QEMU_PAIR_REBUILT and QEMU_PAIR_SOURCE to the
original, display, repeat and source media directories respectively.
Omitting either optional later profile skips its cases. Use the
[small disk inputs](../../jan01/writer-display/writer-inputs) and
matching USB_KERNEL and USB_MODULE for the independent writer tests.

    make GUEST_OS=none test-qemu-pair-media-profiles
    make GUEST_OS=none test-media-writer test-writer-archive
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test management

Four matching profiles passed and all twelve cross-profile substitutions
were rejected. The [writer log](writer.gz) and [18 cases](results.jsonl)
include refusal on hidden and split review without modifying the drive.
The [host suite](host.gz) passed 773 focused tests with 222 ignored.
The [management suite](suite.gz) passed 98 with 132 ignored. These
checks cover artifact handling and disposable QEMU behavior only.
Physical HP, Pi, installed SSH and DMA remain open.
