# agentOS private keyboard media

This kit runs board diagnostics. It contains no SSH enrollment or cluster
runtime. The installer is an x86-64 UEFI disk with a Linux keyboard menu.
It can prepare a different drive for PC99 or a Pi 5B card in a USB reader.
The Pi does not boot the x86 setup image. Real hardware remains untested.

Use a trusted x86-64 Linux operator host and private local directories.
Authenticate the executable and manifest against independently obtained
SHA-256 pins before use. A checksum file carried with the kit alone cannot
establish origin. Check the expected sizes separately. These commands
work in the directory containing agentos-media and transfer. They create
only new regular files. They never select a device.

    set -eu
    umask 077
    : "${TOOL_SHA256:?supply trusted executable digest}"
    : "${TRANSFER_SHA256:?supply trusted manifest digest}"
    test "$(sha256sum agentos-media | cut -c1-64)" = "$TOOL_SHA256"
    ./agentos-media verify transfer "$TRANSFER_SHA256" 8000000000 16000000000
    work=$(mktemp -d /var/tmp/operator.XXXXXXXX)
    ./agentos-media unpack transfer "$TRANSFER_SHA256" 8000000000 16000000000 setup "$work/installer.raw"
    echo "$work"

For optional individual target images replace setup and the final filename
with pc99 and pc99.raw or pi5b and pi5b.raw. Allow the full file size in
free space. Every invocation verifies all three streams. Require exit zero
and a matching JSON receipt. A late sync or output failure can leave a
file in place. Inspect before retrying and use a new path.

The base installer is 134217728 bytes. The target capacities in this kit
are exact byte counts on 512-byte logical sectors. Nominal product labels
do not establish capacity. Never pad or truncate a disk. If any size
differs, regenerate fitted media and repeat the keyboard rehearsal.
Keep enrolled management media separate. Do not perform physical writes
without approval of the exact operation, inventory, impact and recovery.
