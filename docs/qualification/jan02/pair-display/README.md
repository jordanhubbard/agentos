# Console kit for a heterogeneous QEMU pair

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Base](base) · [Versions](versions)

This is a private keyboard installation for PC99 and Arm virt admission
workloads on one Linux KVM host. The x86 UEFI setup VM has no NIC or
SSH. Later management shells belong to separate isolated Linux VMs.
The Arm virt disk runs an AArch64 workload under TCG. Never attach
physical devices or use these images for HP or Raspberry Pi installation.

## Operator instructions

Use the trusted private pair-console.tar.gz archive matching [pack.log](pack.log).
Authenticate its digest independently. Extract to a fresh private directory
and verify SHA256SUMS before following OPERATOR.md. Use the same prerequisites
and environment as the [original kit](../../jan01/pair-receive/OPERATOR.md)
through creation of PAIR_STATE, with kit pointing to the extracted directory.
Run these commands from the matching agentOS checkout, stopping at any failure.

    set -eu
    QEMU_PAIR_MEDIA="$kit/media" make GUEST_OS=none install-qemu-pair-console
    make GUEST_OS=none check-qemu-pair
    make GUEST_OS=none boot-qemu-pair
    make GUEST_OS=none check-qemu-pair

Keep the state private. Never reuse a failed request or bypass preflight.
For a refused initial installation see [the refusal procedure](../first-arm-refusal/).
Later boots use the same [saved pair management](../pair-runtime/).

## Artifact boundary

The [new target](../../../../mk/qualification.mk) selects an explicit
[compiled profile](../../../../xtask/tests/management/usb_boot.rs).
The [original pin](../../jan01/pair-keyboard/build.sha256) remains
exclusive to the original receiver. Neither accepts an arbitrary
manifest. Both use the same firmware and independent payload checks.
The new [setup pin](build.sha256) is for this exact private build.

The external agentos-prep checkout at 57af5c1850e82b1cd0d6004f531e4542a0806541
contains boot/PAIR.md, the build targets and screen captures. It has no
configured remote. The external renderer runs with installer privileges.
The [build log](console.gz) records the source and base checks, 22 unchanged
regular files, EFI readback and admission archive allowlist. Only the
menu executable replaced its original hard link to PID 1. Archive
metadata differs. An independent rebuild matched the menu executable
but changed the disk digest. The [export guard](repin.log) refused it.
Preserve the [exact artifact](media.sha256) for replay. We compared
both files from the [unpacked archive](receive.log) with the originals.

Cross-profile substitutions failed the setup hash in [both](reject-original.json)
[directions](reject-console.json). [Modified firmware](reject-firmware.json)
and [extra input](reject-extra.json) failed before keyboard launch.
To repeat, use fresh PAIR_STATE paths and point each install command
at the opposite two-file media directory. For the firmware case use a
private copy with one byte appended to port-boot.bin. Add a third file
to exercise the directory check. Each command must exit nonzero with
the indicated failure, no keyboard output and no published media.

## Validation

The [first keyboard session](keyboard.json) cancelled each selection
without writing and verified both full disk hashes. The [overall
install](install.gz) failed. The PC completed 32 calls, but the fourth
Arm counter reached only 2544 against the 4096 floor after 500211913 ns.
No pause was injected. [Offline inspection](refusal.json) verified
the stopped pair and the unconfirmed request. Keep this journal fenced.
The replay covers the [actual evidence](refused/) and rejects adding
a synthetic pause record. The cause remains unknown.

The [unpacked kit](received.gz) reproduced the exact keyboard receipt
in a new private directory. This second default-mask installation also
[failed Arm admission](received-refusal.json), with a fourth sample of
2347. In both cases the six replies and the journal matched the
manager's refusal, four VMs exited and no pair was published.
No threshold, CPU budget, workload, firmware or host governor was
changed. The defaults remain unreliable on this test host.

[Management](suite.gz) passed 98 tests with 129 ignored, including
the injected and natural refusal replays. [Host checks](host2.gz)
passed with 773 passing and 222 ignored in the xtask library suite.

    cargo test --locked --offline -p xtask --test management
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

The [dedicated input regression](profiles.gz) stages both real profiles,
crosses them, then rejects a substituted firmware file, a firmware symlink
and an extra manifest in private scratch. It starts no QEMU process.

    QEMU_PAIR_ORIGINAL="$original/media" QEMU_PAIR_MEDIA="$kit/media" \
      make GUEST_OS=none test-qemu-pair-media-profiles

With this additional ignored test, the [final management run](suite3.gz)
passed 98 with 130 ignored. [Final host checks](host3.gz) passed with
the same library counts. Only test and documentation changes followed
the initial live launch. No seL4 or scheduling policy change is proposed.

## CPU placement checks

The [first follow-up](compact-criteria.txt) used CPUs 16–31 on this
[host](topology.txt), one thread per core. The [other set](smt-criteria.txt)
uses CPUs 0–15, two threads per core. Prefix each Make command above
with taskset -c and the corresponding range. Use a separate fresh state
for each set, and stop at the first nonzero status. The mask applies
to the harness and children. No exclusive CPU or frequency control.
These single observations do not justify changing affinity defaults.

The [16–31 installation](compact.gz) verified both disks but
[stopped at 2271](compact-refusal.json) on the fourth Arm reply.
Neither this attempt nor either default attempt reached a saved boot.

On CPUs 0–15 [all four commands](smt.rc) succeeded from the unpacked kit.
[Setup](smt/result.json) took 113.909 seconds and preserved disk identities.
PC99 completed 32 calls on each boot. The Arm counters went from 44 to
9853 [initially](smt/placement.json) and from 423 to 9176 [on restart](smt/boot-1/placement.json).
The new managers [challenged prior identities](smt/boot-1/challenges.jsonl).
[Generation 1](smt/boot-1/result.json) retained six history entries,
including two deliberate unconfirmed negative probes. The [log](smt.gz)
ends at preflight for boot 2. This is a cold boot of saved disks, not
migration, continuous execution or qualification of two physical hosts.
Three of four installations failed the Arm timing requirement.

For this one successful configuration, keep all original environment
settings and use the following commands with a fresh PAIR_STATE.

    export QEMU_PAIR_MEDIA="$kit/media"
    taskset -c 0-15 make GUEST_OS=none install-qemu-pair-console
    taskset -c 0-15 make GUEST_OS=none check-qemu-pair
    taskset -c 0-15 make GUEST_OS=none boot-qemu-pair
    taskset -c 0-15 make GUEST_OS=none check-qemu-pair
