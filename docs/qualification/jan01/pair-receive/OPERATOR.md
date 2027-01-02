# Install the two-member QEMU pair from a private kit

These are PC99 and Arm virt admission workloads for a Linux KVM host.
The Arm disk is for QEMU virt only. Never put these files on physical
drives. The separate diagnostic kit supports preparing Pi 5B media.

Use the matching agentOS checkout and its management prerequisites.
Set MGMT_DEPS to the pinned dependency directory. Allow loopback SSH,
KVM, QEMU system emulators for x86-64 and Arm64, OVMF, AAVMF, the
management build toolchain, cached Cargo crates and private scratch.
Choose a short local path on the same filesystem as TMPDIR supporting
hard links and advisory locks. Set kit to the trusted absolute directory
containing this file and the media subdirectory. Run from the checkout.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export MGMT_DEPS
    unset MGMT_ARM PC99_ADMIT_DISK USB_MODULE INSTALLER_PRIVATE_EXPORT
    unset AOS_PC99_DISPLAY MGMT_PUB PAIR_DEBUG_SECONDS AOS_TEST_ADDRESS
    unset PC99_BYTES PI5B_BYTES
    export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_LATE_FLAGS=1
    export AOS_PORT_AUDIT=1 AOS_QUEUE_AUDIT=1
    export PAIR_STATE="$(mktemp -d)/state"
    echo "$PAIR_STATE"
    QEMU_PAIR_MEDIA="$kit/media" make GUEST_OS=none install-qemu-pair-media
    make GUEST_OS=none check-qemu-pair
    make GUEST_OS=none boot-qemu-pair
    make GUEST_OS=none check-qemu-pair
    MGMT_JOURNAL="$PAIR_STATE/journal" make -s GUEST_OS=none management-journal-list | jq length

Keep the resulting PAIR_STATE directory and its original files for
subsequent boots. Restore the environment above with PAIR_STATE set
to that exact path. Skip creation and installation. Preflight before
booting. Do not copy the state tree to resume it, replace disk files,
retry incomplete writes or remove the journal to bypass a failed check.

Installation and boot each run bounded tests and stop the machines.
The installer exposes no SSH. To inspect a later boot through the
independent management shells set PAIR_DEBUG_SECONDS as described
in docs/qualification/jan01/pair-access/README.md. Keep credentials
private. This exercise establishes no physical isolation or migration.

If initial Arm admission fails, stop and preserve the private state.
For a terminal short run with install-refusal.json use the same PAIR_STATE
and run the following read-only check.

    make -s GUEST_OS=none inspect-qemu-install-refusal

Success confirms the refusal only. Keep the request fenced even if the
check fails. Never resume this installation, delete claims or resubmit.
For another disposable installation use a fresh state and enrollment.
See docs/qualification/jan02/first-arm-refusal/README.md for evidence.
