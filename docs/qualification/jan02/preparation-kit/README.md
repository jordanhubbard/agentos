# Prepare and verify all three diagnostic disks on another Linux installation

[Criteria](criteria.txt) · [Base](base) · [Tools](../../../../tools/media-writer/PREPARATION.md) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

## Builder

Use a trusted Linux x86-64 builder with the [locked dependencies](../installer-drivers/),
a successful keyboard menu result, its original directories and supporting
receipts. Keep the review digest separately from the files. The builder
must be able to rebuild the [setup programs](../../jan01/writer-rebuild/).
Use new private output directories.

```sh
set -eu
umask 077
export MENU_DIR=/absolute/path/to/reviewed/keyboard-run
export MENU_SHA256=$(sha256sum <"$MENU_DIR/result.json" | cut -c1-64)
private=$(mktemp -d)
PRIVATE_OUT="$private/media" make GUEST_OS=none export-keyboard-preparation
```

The resulting keyboard.tar includes a verified transfer, setup program
sources, [disk hashes](disks.sha256) and [preparation tools](contents).
The embedded x86-64 UEFI setup disk includes the keyboard installer and
writer. No standalone device writer or SSH enrollment is exported.
Keep the archive private. The included installer program sources cannot
rebuild all third-party components. Distribution clearance is outstanding.

For the tools alone, including SSH disk extraction, run
`PRIVATE_OUT="$private/tools" make GUEST_OS=none export-media-preparation`.
This produces preparation.tar with no disk images, writer or keys,
even if MENU_DIR is set. For the distinct private SSH disk follow the
[SSH handoff](../ssh-transfer/). Protect its embedded host key and keep
the operator key separate.

## Receiver

Authenticate the archive SHA-256 via a separate trusted channel before
extraction. Use a private parent and compatible Linux x86-64 with GNU tar,
coreutils and the required [libraries](dependencies). This build references
glibc symbols through 2.39, libgcc_s.so.1 and libcrypto.so.3. No second
physical workstation or alternative libc distribution was tested.

```sh
set -eu
umask 077
printf '%s  keyboard.tar\n' "$TRUSTED_SHA256" | sha256sum --strict -c -
mkdir -m700 received
tar -C received -xf keyboard.tar
cd received
sha256sum --strict -c SHA256SUMS
cat KEYBOARD.md START.md
```

Use KEYBOARD.md for exact extraction commands and START.md for readback.
Whole disks must match the reviewed capacities. The [example kit](kit.sha256)
uses synthetic sizes (136315904 PC, 251660288 Pi, 268435968 setup bytes).
Rebuild using [actual approved inventory](../usb-plan/) before hardware use.
Never infer permission to access a device from a receipt. No device write
or physical deployment is authorized here.

## Verification scope

The readback command accepts three explicit device paths and three distinct
lowercase raw hashes in PC, Pi, setup order. It validates the syntax before
device inspection. It accepts write-protected drives, while capacity planning
still refuses them. Each two-pass inventory checks for duplicate identities
and changes. Between inventories the client invokes the existing read-only
checker per disk and requires success plus the exact identity, byte count
and digest response. Only then does it emit one verified result. Its nested
inventory remains a v1 listing. No atomic three-disk snapshot, card continuity,
firmware compatibility, write durability or boot guarantee follows.

[Initial compilation](unit-first.gz) needed equality on the full inventory.
[Tests](build.gz) passed after deriving it. The [first rehearsal](run.gz)
worked but the stripped tools retained local registry paths. The export now
remaps source and Cargo paths and checks for the build and home directories.
The [final rehearsal](remapped.gz) used the resulting kit in fresh scratch
without a checkout for the receiver. QEMU booted a separate networkless
Linux kernel with only the planner, readback helper, loader, runtime
libraries, USB module and test init. Host KVM, pinned [kernel and module](versions)
and three distinct fixture capacities are required. Only the test init maps
the virtual drives by capacity. The actual tool always takes explicit paths.

```sh
export TRANSFER_DIR=$(jq -er .transfer.directory "$MENU_DIR/result.json")
export TRANSFER_SHA256=$(jq -er .transfer.manifest_sha256 "$MENU_DIR/result.json")
export PC99_BYTES=$(jq -er .pc99_bytes "$MENU_DIR/result.json")
export PI5B_BYTES=$(jq -er .pi5b_bytes "$MENU_DIR/result.json")
export SETUP_BYTES=$(jq -er .setup_bytes "$MENU_DIR/result.json")
make GUEST_OS=none test-media-preparation
make GUEST_OS=none test-media-plan-usb
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)/host"
```

All three [scenarios](results.jsonl) preserved their before-run disk hashes.
The [valid run](valid.log.gz) verified the write-protected PC and two
writable virtual drives. [Swapped pins](swapped.log.gz) and [last-sector
damage](damaged.log.gz) yielded no success object. The original [inventory
matrix](inventory.jsonl) passed all six cases. [Host](host.log.gz) passed
including 767 focused xtask tests with 219 ignored.

The [combined export](kit.gz) and [repeat](repeat.log.gz) were byte-identical
on this host. A [wrong menu hash](bad.log.gz) failed before publication.
The [enclosed binaries](SHA256SUMS) matched the tools used in QEMU and the
receiver [verified and extracted](receive.gz) all three images under a
cleared environment with only HOME, PATH and TMPDIR supplied. These images
come from the [earlier keyboard run](../installer-drivers/keyboard.json).
They support diagnostic testing only. Cluster deployment and public release remain open.
