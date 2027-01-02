# Repeat the private option 4 rehearsal on madmax

Use a checkout containing this change and the [compact prerequisites](../../jan01/ssh-menu/).
This x86-64 UEFI Linux manager contains private credentials. Keep the
operator key separate from the disk. Never publish the directory, copy
it to a drive or use the synthetic disk sizes on hardware. Only the
manager offers a [pinned SSH shell](../../jan01/ssh-access/OPERATOR.md).
The PC and Pi outputs are diagnostics. This test uses disposable files.

Run from the repository root. The absolute prerequisite paths below
refer to the original lab and may need rebuilding if scratch is cleaned.
Trust the checkout independently before using its checksum list.

```sh
set -eu
umask 077
dest="$HOME/.local/share/agentos/ssh-menu.fzXjSbkT"
e="$PWD/docs/qualification/jan02/ssh-menu-verify"
(cd "$dest" && sha256sum -c "$e/SHA256SUMS")
pin="$dest/pins.json"
export MGMT_PROFILE=compact TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export MGMT_ARM=/var/tmp/aos-port.Vk5ufgDf/four/admission
export MGMT_DEPS=/home/jkh/.cache/agentos/next.ftY9dNpZ/period/preflight/fence495/dep
export USB_MODULE=/var/tmp/aos-rebuilt-menu.Ch9oZN0W/setup/usb.ko.zst
unset INSTALLER_PRIVATE_EXPORT MGMT_PUB
export INSTALLER_OUT="$dest/current" SSH_SETUP_RAW="$dest/ssh-setup.raw"
export INSTALLER_SHA256=$(jq -er .base_sha256 "$pin") INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$pin")
export SSH_SETUP_SHA256=$(jq -er .sha256 "$pin") PC99_SHA256=$(jq -er .pc99_sha256 "$pin") PI5B_SHA256=$(jq -er .pi5b_sha256 "$pin")
export SETUP_BYTES=201327104 PC99_BYTES=136315904 PI5B_BYTES=251660288
export PI_READER="$dest/virtboot.bin" BOOT_RECEIPT="$INSTALLER_OUT/provision.json" MGMT_RESULT="$(mktemp -d)/run"
make GUEST_OS=none test-installer-ssh-menu-targets
cmp "$MGMT_RESULT/targets.json" "$e/diag/targets.json"
```
