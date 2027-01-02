# Replay the private keyboard images on madmax

Use the agentOS checkout containing this guide. Keep the directory private.
Only regular files and disposable virtual disks are needed. These small
diagnostics do not fit arbitrary physical devices. Neither variant provides
an SSH server. Do not flash these images to HP or Pi hardware.

* compact contains the 134217728 byte setup transfer.
* fitted contains the 268435968 byte setup transfer.
* Each corresponding directory ending in -images contains the raw x86-64
  UEFI setup, PC99 disk (136315904 bytes) and Pi 5B disk (251660288 bytes).
* virtboot.bin is the independently pinned Arm reader for QEMU.
  The Pi payload itself has not run in this rehearsal.

Run from the repository root on the original Linux/KVM host, with the
[setup dependencies](../../jan01/usb-local/) available. Use the independently
retained checksums in the repository. The two builds have different PC
disk identities. Keep each transfer together.

```sh
set -eu
umask 077
d="$HOME/.local/share/agentos/menu-transfer.7CUY0vhs"
e="$PWD/docs/qualification/jan02/menu-transfer-boot"
(cd "$d" && sha256sum -c "$e/SHA256SUMS")
unset KEYBOARD_ARCHIVE AOS_PC99_DISPLAY
export TMPDIR=/var/tmp MGMT_PROFILE=compact
export PC99_BYTES=136315904 PI5B_BYTES=251660288 PI_READER="$d/virtboot.bin"
run=$(mktemp -d)
for name in compact fitted; do
    case "$name" in compact) record=compact ;; fitted) record=final ;; esac
    export TRANSFER_DIR="$d/$name" MGMT_RESULT="$run/$name"
    TRANSFER_SHA256=$(jq -er .transfer.manifest_sha256 "$e/$record/result.json")
    TRANSFER_SETUP_BYTES=$(jq -er .setup_bytes "$e/$record/result.json")
    export TRANSFER_SHA256 TRANSFER_SETUP_BYTES
    export TRANSFER_RAW="$run/$name.raw"
    make GUEST_OS=none verify-installer-transfer unpack-installer-transfer test-installer-written-targets
    cmp "$TRANSFER_RAW" "$d/$name-images/agentos-setup-x86_64.raw"
    cmp "$MGMT_RESULT/result.json" "$e/$record/written.json"
done
```

Keep the fresh run directory for review. Any missing success receipt,
unexpected checksum or changed disk identity is a reason to stop.
