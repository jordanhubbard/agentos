# Repeatable keyboard setup for the disposable QEMU pair

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Host tools](versions) · [Parent](base)

This private archive contains an x86-64 UEFI keyboard installer for
PC99 and Arm virt admission workloads, plus Arm firmware. Use QEMU
only. It has no installer SSH. Separate Linux managers provide runtime
SSH. The HP and Pi diagnostic payloads travel in a different archive.
Never use these test fixtures on physical drives.

## Receive

Authenticate the private pair-console.tar.gz against the independent
[archive digest](kit1.log). Extract into a new private directory and
check the five files with sha256sum --strict -c SHA256SUMS. Compare
the manifest with [kit.sha256](kit.sha256). Follow OPERATOR.md in
that directory. It uses the [original environment](../../jan01/pair-receive/OPERATOR.md)
and changes the installation command. The following reproduces the
CPU affinity on this host, with kit and a new PAIR_STATE already set.

    set -eu
    export QEMU_PAIR_MEDIA="$kit/media"
    for t in install-qemu-pair-rebuilt check-qemu-pair boot-qemu-pair check-qemu-pair
    do
        taskset -c 0-15 make GUEST_OS=none "$t"
    done

Stop on failure. Keep all state, including failed journals, private.
For a short initial Arm sample follow the [refusal procedure](../first-arm-refusal/).
The earlier [admission misses](../pair-display/) still apply. A successful
sample cannot establish reliable timing across hosts or affinity masks.

## Profile checks

The receiver keeps [three separate pins](../../../../xtask/tests/management/usb_boot.rs).
All successful paths enter the same installer after staging. No caller
can select a digest. To replay [the matrix](profiles.gz) set the three
variables to absolute paths to the original, earlier display and
rebuilt two-file directories respectively.

    export QEMU_PAIR_ORIGINAL QEMU_PAIR_MEDIA QEMU_PAIR_REBUILT
    make GUEST_OS=none test-qemu-pair-media-profiles
    cargo test --locked --offline -p xtask --test management
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

Without QEMU_PAIR_REBUILT only the original two profiles are tested.
All three matches and six cross-profile refusals passed. The test
also rejects wrong firmware, a firmware symlink and an extra file.
Separate invocations of install-qemu-pair-rebuilt with fresh state
rejected the [earlier display](refuse-prior.json) and a [copy with byte
zero overwritten](refuse-tampered.json) before keyboard launch.
The [management suite](suite.gz) passed 98 with 131 ignored. The
[host suite](host.gz) passed with 773 focused tests and 222 ignored.
This change is confined to receiving test artifacts. No new kernel,
physical boot, DMA, guest migration or production qualification follows.

## Observed behavior

The [installer](keyboard-result.json) cancelled both selections with
zero bytes written, then prepared and read back both disks. The
[install](result.json), preflight, [saved boot](boot-1-result.json)
and second preflight [all exited zero](run.rc). The [log](run.gz)
shows the next available boot advanced from 1 to 2. The [receipts](placements.json)
show 32 PC calls on each run and Arm counters advancing from 79 to
10134 and from 397 to 9812. Both PC receipts rejected duplicate work.
One host, Linux KVM for PC and Arm TCG, CPUs 0–15 on an i9-14900KF.
These results are specific to the disposable admission workloads.

The external agentos-prep builder at e2081b8d2a5c5266112866c2883865aa5a035cca
uses the same embedded source inputs as [the previous display](../pair-display/).
Its boot/REPEAT.md describes make repeat-setup with the original
two-file pair and private diagnostic keyboard archive. Sorted newc,
fixed time and ownership, content-derived GPT IDs and invariant FAT
formatting now produce [matching bytes](compare.txt) including the
[second package](kit2.log). Identical copies share volume IDs. Attach
only one setup image. The verification scope is one toolchain on one
host. SSH enrollment and state remain separate and private.

The [clean source replay](fresh.gz) also rebuilt both raw disks and the pair archive byte for byte after extracting the pinned inputs again.
