# Taking a fitted keyboard installer to another Linux host

Choose **3** in the [build menu](../keyboard-menu/) to prepare a separate
x86-64 UEFI setup drive. Record three independent capacities in bytes.
The installer uses a local keyboard, with no SSH enrollment. Use choice 4
and the [private SSH procedure](../ssh-menu/) if you need the management
service. Never distribute enrolled setup media.

For larger setup drives use the **transfer** entry from the menu result.
**base_transfer** and the underlying package refer to the original 128 MiB
disk. They cannot replace the fitted transfer. Copy only the four files
from the selected directory, plus the agentos-media executable built by
the same checkout using `make GUEST_OS=none media-unpack`. Protect both
hashes separately from the files and confirm the expected sizes with the
operator. Use private, trusted, local storage on a Linux x86-64 host.

Set TOOL_SHA256 and TRANSFER_SHA256 from authenticated records. Set
TRANSFER_DIR to the received directory. Set PC99_BYTES, PI5B_BYTES and
TRANSFER_SETUP_BYTES to the reviewed capacities. Use an absent output.
All sizes must be multiples of 512. The setup range is 128 MiB to 128 GiB.
Allow room for the entire setup image.

    set -eu
    umask 077
    test "$(sha256sum agentos-media | cut -c1-64)" = "$TOOL_SHA256"
    work=$(mktemp -d /var/tmp/agentos-operator.XXXXXXXX)
    ./agentos-media --setup-bytes "$TRANSFER_SETUP_BYTES" unpack \
      "$TRANSFER_DIR" "$TRANSFER_SHA256" "$PC99_BYTES" "$PI5B_BYTES" \
      setup "$work/installer.raw"
    sha256sum "$work/installer.raw"
    sgdisk -v "$work/installer.raw"

Require a successful exit and compare the receipt and file digest with
the reviewed setup hash. Inspect GPT verification for warnings. To check
without extraction, use verify instead of unpack and omit the final two
arguments. The receiver defaults to the base capacity. A fitted manifest
requires the explicit size for every operation including PC99 or Pi 5B
extraction.

This produces regular files only. The setup disk prepares PC99 and Pi 5B
diagnostic media. The Pi cannot boot the x86 installer. These images do
not establish physical compatibility or a working hardware cluster.
Do not pad or truncate images. Obtain approval for the exact operation,
device identities, impact and recovery before writing physical media.
