# Rehearse a fitted SSH setup larger than the initrd file limit

The [original USB chain](../ssh-usb-chain/) pinned setup to 201327104
bytes. That remains the default when SETUP_BYTES is absent. The new
test uses **4294967808 bytes**, 512 bytes beyond 4 GiB. This is a
synthetic size. The test writes only disposable regular files attached
as USB disks inside QEMU. No SSH images, keys or installed systems are
provided here. Keep the Linux management disk private.

## Reproduction

Use the [compact diagnostic prerequisites](../ssh-menu-verify/), the
[USB writer inputs](../../jan01/media-readback/inputs), Linux KVM and
a private local TMPDIR with ample space for multiple expanded images.
Use the matching absolute PAIR_INPUT, MGMT_DEPS, MGMT_ARM, USB_KERNEL
and USB_MODULE paths. Run as the ordinary build user. The CPU sets below
refer to the original machine.

```sh
set -eu
umask 077
export MGMT_PROFILE=compact CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
unset PI_REBUILT PC_REBUILT MGMT_PUB INSTALLER_PRIVATE_EXPORT SETUP_BYTES
export SSH_MENU_OUT="$(mktemp -d)/new"
taskset -c 0-7 make GUEST_OS=none install-media <docs/qualification/jan02/ssh-usb-size/answers
src="$SSH_MENU_OUT"
r="$src/rotation/result.json"
jq -e '.passed and .physical==false and .bytes==4294967808 and .pi_uart_control==false' "$r"
export INSTALLER_OUT="$src/current" SSH_SETUP_RAW="$src/ssh-setup.raw"
export BOOT_RECEIPT="$INSTALLER_OUT/provision.json" PI_READER="$PAIR_INPUT/arm/virtboot.bin"
export SETUP_BYTES=$(jq -er .bytes "$r") INSTALLER_SHA256=$(jq -er .source_sha256 "$r") INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$r")
export SSH_SETUP_SHA256=$(jq -er .installer_sha256 "$r")
export PC99_BYTES=$(jq -er .evidence.pc99.bytes "$BOOT_RECEIPT") PI5B_BYTES=$(jq -er .evidence.pi5b.bytes "$BOOT_RECEIPT")
export PC99_SHA256=$(jq -er .evidence.pc99.sha256 "$BOOT_RECEIPT") PI5B_SHA256=$(jq -er .evidence.pi5b.sha256 "$BOOT_RECEIPT")
unset SSH_MENU_OUT PAIR_INPUT MGMT_RESULT
taskset -c 8-15 make GUEST_OS=none test-ssh-usb-install
```

Authenticate the receipts separately when crossing machines. The run here
started the USB rehearsal after the rotation receipt was committed while
the original menu was checking the same read-only source independently.
Require both runs to succeed. No private material belongs in the keyboard
transfer archive. Root SSH is on the dedicated setup manager only.

## How the source fits

The [fitter](../../../../xtask/tests/management/fit_setup.rs) puts the
end of the EFI system partition at byte offset 133169152 exclusive.
For setup images larger than the historical fixture, the writer test
packs that prefix and the final 16896 bytes into one 133186048-byte
entry. The newc format cannot encode a 4 GiB file in one entry.
[Test init](../../../../tools/media-writer/test-init.c) constructs a sparse
file on tmpfs with the backup GPT at the specified end. A changed layout
with nonzero bytes in the gap fails the production writer's full digest
before the target is opened. A successful write still requires a full
comparison with the original host file. Readback boots exclude the source.
The small fixture and generic tests retain 45 seconds per QEMU launch.
Larger ones add 45 seconds per started GiB per writer/readback boot for
full-disk I/O. This is a harness timeout, not a performance guarantee.

## Negative cases

With the same USB inputs, create a fresh regular file in private scratch.
Both invocations must fail. The first supplies a different size. The second
pins the **actual** digest of a nonzero gap and requires the writer to
reject the reconstruction. Check diagnostic.log for SHA-256 mismatch,
writer exit 1 and absence of the confirmation prompt.

```sh
export SSH_SETUP_RAW="$(mktemp -d)/pad"
truncate -s 268435968 "$SSH_SETUP_RAW"
printf X | dd of="$SSH_SETUP_RAW" bs=1 seek=150000000 conv=notrunc status=none
export SSH_SETUP_SHA256=$(sha256sum <"$SSH_SETUP_RAW" | cut -d' ' -f1)
for size in 268435456 268435968; do
  if SETUP_BYTES="$size" make GUEST_OS=none test-ssh-usb-install; then exit 1; fi
done
```

## Observations

On this [Linux KVM host](versions), the [menu](menu.json) produced a fresh
[enrollment](rotation.json). The [writer](diagnostic.gz) reached power
down at 14.502360 guest seconds. The [good readback](readback-diagnostic.gz)
matched the full disk digest, and the [damaged duplicate](readback-damaged.gz)
was rejected. Compare the [writer inventory](initrd-list) with the
[damaged readback inventory](readback-list). The latter omits raw.
These guest timestamps are not measurements of physical USB performance.

The [copied setup](write.json) recorded 54464 ms in its monitored stage.
Its [target checks](targets.json) matched the [original](expected.json)
byte for byte, including both PC boots and the Arm reader's Pi payload
hash. The [operator session](operator.json) saw the display and UART,
rejected stale access and recorded revocation. The Pi payload did not run.

The [padding probe](neg268435968/serial.gz) reached the intended digest
refusal before confirmation. Both negative Make exits were 2. The original
[control](control/results.jsonl) with SETUP_BYTES unset passed four checks.
Use the [prior control environment](../../jan01/ssh-cold/) for that profile.
The [ordinary writer](writer/results.jsonl) passed 18 cases with BOOT_DISKS
from the small writer fixture. [Host regressions](host.gz) include 766
focused xtask passes and 219 ignored. The same unused-function warnings
remain. No full OS gate or production code change in this test increment.

```sh
make GUEST_OS=none test-control-usb-readback
make GUEST_OS=none test-media-writer
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)/host"
```

[All five stages](results.jsonl) passed. The final [SSH debug boot](debug.json)
used zero writable disks and matched the [original debug receipt](direct-debug.json)
byte for byte. [Normal cleanup](cleanup) removed both scratch disks, the
staged input and initrd. The private source remains on the build host.
The full [Make output](large.gz) records the writer and receiver checks.
