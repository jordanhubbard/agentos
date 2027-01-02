# Reproduce the PC99 EFI from private GRUB packages

[Criteria](criteria.txt) · [Signed-index inputs](result.json) · [Notice hashes](SHA256SUMS) · [PC build](../pc-source-sdk/)

The standalone EFI maker is grub2-common 2.14-2ubuntu2.1 from
grub2 in resolute-updates. Its x86_64-efi modules and kernel image
come from grub-efi-amd64-bin 2.14-2ubuntu1 built from grub2-unsigned
in resolute. A tool version string alone misses that second dependency.
The [existing installer inventory](../../jan01/usb-transfer/components.tsv)
already pins both source versions. This path also checks the corresponding
amd64 package entries in the same authenticated snapshots.

## Reproduce

Use the [Ubuntu source prerequisites](../../jan01/usb-sources/),
dpkg-deb, [PC tools](../../jan01/usb-pcbuild/versions), private
local directories, the normal GNU userland and trusted host libraries.
Set PC_BUILD to the absolute work/build directory from the
[source build](../pc-source-sdk/). The three boot inputs must match
[the existing pins](../../../../boards/installer/pc-rebuild.sha256).
Only fetch-pc-grub requires network access. Do not install these
packages on the host.

```sh
set -eu
umask 077
export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
lab=$(mktemp -d)
MGMT_RESULT="$lab/fetch" make GUEST_OS=none fetch-pc-grub
export GRUB_INPUTS="$lab/fetch/archives"
MGMT_RESULT="$lab/efi" make GUEST_OS=none rebuild-pc-efi
cmp "$lab/fetch/result.json" "$lab/efi/result.json"
cmp "$PC_BUILD/agentos-pc99.efi" "$lab/efi/agentos-pc99.efi"
cmp docs/qualification/jan02/pc-grub-inputs/SHA256SUMS "$lab/efi/notices/SHA256SUMS"
```

The [fetch](fetch.gz) retains 14 files. Offline replay verifies the
complete set before unpacking either binary. Both [changelogs](unpacked.json)
matched. [dpkg-source](extract.gz) warned about unverifiable inline
signatures on both descriptors. Authentication here relies on the
Ubuntu archive signatures and digest chain. The source notices and
GPL-3 text are private review material. The build uses the packaged
binaries. Compilation of GRUB from source and clearance to redistribute
the complete media remain unverified.

The [initial run](first.gz), [final build](final.gz) and [repeat](repeat.gz)
matched the pinned EFI. The final two also produced identical notice
directories after adding the common text. [Selected strace records](opens)
from the final run show the extracted executable and module tree.
No absolute /usr/lib/grub/ open appeared in the openat and execve trace.
Host tools, libraries and environment remain trusted.

## Reassemble and exercise the disk

Use the disk portion of the existing [Make recipe](../../../../boards/installer/pc-rebuild.mk)
in fresh scratch. Set MGMT_DEPS as for the PC build. This writes a
regular disk image in scratch and uses a read-only virtual USB device.

```sh
mkdir "$lab/disk"
cp -r "$PC_BUILD/boot" "$lab/disk/"
cp "$lab/efi/agentos-pc99.efi" "$lab/disk/"
cp boards/installer/pc-rebuild.sha256 "$lab/"
{
  printf 'all:\n\t@set -eu; export TZ=UTC SOURCE_DATE_EPOCH=1720396800; \\\n'
  sed -n '/truncate -s 66M/,$p' boards/installer/pc-rebuild.mk
} >"$lab/disk/Makefile"
make -C "$lab/disk"
export PC_REBUILT="$lab/disk/agentos-pc99.raw"
cmp "$PC_REBUILT" "$PC_BUILD/agentos-pc99.raw"
MGMT_RESULT="$lab/usb" make GUEST_OS=none test-rebuilt-pc-usb
```

The [disk](disk.gz) matched all six pins. The [QEMU USB test](usb.gz)
reached [64 bars in 4731 ms](display.json) with [serial and networking
off](usb-runtime.launch). The [frame](pc.ppm.gz) matched despite
[TCG warnings](usb-runtime.qemu). The development signing seed is
public. This diagnostic is unsuitable for production trust. Physical
Ryzen compatibility and installed runtime behavior remain untested.

## Challenges and regression

Replace byte zero with x in a private copy of each input separately.
[Tool](tool.gz), [modules](modules.gz), [unsigned source descriptor](source.gz)
and [grub.cfg](cfg.gz) each failed with Make exit 2 and a digest
mismatch. None published an EFI or notice directory.

The original keyboard [verification](before.gz) and subsequent
[notice export](regression.gz) produced identical result.json.
The full nine-package [notice hashes](../installer-notices/SHA256SUMS)
also matched. Use INSTALLER_SOURCES from the full keyboard bundle.

```sh
MGMT_RESULT="$lab/check" make GUEST_OS=none verify-installer-sources
MGMT_RESULT="$lab/notices" make GUEST_OS=none export-installer-notices
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$lab/host"
```

[Management](unit.gz) passed 93 with 125 ignored. The new
binary selection test passed. [Host](host.gz) passed including 771 xtask
library tests with 221 ignored. No target OS code was changed.
