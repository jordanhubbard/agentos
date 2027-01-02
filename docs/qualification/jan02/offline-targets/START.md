# Private agentOS QEMU keyboard trial

Run as an ordinary user on a trusted Linux x86-64 KVM host. Do not attach
hardware, write these synthetic capacities to devices or redistribute this
kit. The unmodified 128 MiB setup disk boots a Linux keyboard installer.
It has no SSH enrollment. It prepares two disposable diagnostics. There is
no persistent physical cluster in these images.

Use a clean agentOS source checkout at the commit in agentos-revision.
Set AOS to its absolute path. Prepare the normal offline Cargo dependencies
and lockfile. Use the receiver prerequisites in OFFLINE.md, plus KVM,
OVMF at /usr/share/ovmf/OVMF.fd, QEMU x86-64 and AArch64, mtools, cpio,
dosfstools, gdisk and util-linux. Use private paths without spaces or
commas. Verify SHA256SUMS against the independently supplied digest first.
From this directory run

    set -eu
    umask 077
    kit=$PWD
    sha256sum --strict -c SHA256SUMS
    test "$(git -C "$AOS" rev-parse HEAD)" = "$(cat agentos-revision)"
    export RECEIVED=$(mktemp -d)
    (cd "$RECEIVED" && tar xf "$kit/keyboard-offline.tar.gz" && make offline-check)
    export PI_READER="$kit/virtboot.bin" MGMT_RESULT="$RECEIVED/results"
    make -C "$AOS" GUEST_OS=none test-installer-offline-targets
    cmp "$kit/expected.json" "$MGMT_RESULT/result.json"
    echo "$MGMT_RESULT"

Inspect keyboard/menu.png, keyboard/result.json and result.json there.
The test checks two PC boots and the Arm reader's Pi payload hash.
It never executes the Pi payload. To drive the menu manually, see
OFFLINE.md and boot/START.md inside the receiver. Keep this local lab
separate from any SSH-enabled management trial.
