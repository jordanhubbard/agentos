# USB writer confirmation over SSH

[Criteria](criteria.txt) · [Writer](../../../../tools/media-writer/) ·
[Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

In a private KVM boot of the x86 UEFI installer, the SSH client sent
the target path followed immediately by a second line containing the
correct WRITE response. Once the writer printed its prompt, the client
sent only Enter. The [original run](before/queued.gz) wrote and verified
the entire virtual PC disk. The failing regression is preserved in
[before/result.json](before/result.json).

The Linux writer now checks output, requires a terminal and discards
pending input with TCIFLUSH before printing the confirmation request.
The SSH test requires the complete response echoed before the writer
banner, refusal before the blank scan and exit 1. After a second ordinary
cancellation the host compares the whole PC target to zero. Both board
writes must then succeed with a response sent after the prompt, pass
guest readback and match independent host digests after shutdown.

This protects against input already queued at the terminal. It cannot
prove human intent. A network or terminal can still deliver text later.
Root can bypass the program. Keep private enrollment keys separate and
use a trusted terminal. Existing installer images require rebuilding
to receive the fix. No actual disk or Pi hardware was used.

## Repeat with disposable disks

Use [capacity test inputs](../usb-capacity/) and their exact paired
sizes. Set BOOT_DISKS and BOOT_RECEIPT to the corresponding provision.
Use private scratch storage. Leave INSTALLER_PRIVATE_EXPORT unset unless
creating a new private enrollment in an absent absolute directory.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    work=$(mktemp -d)
    export PC99_BYTES=136315392 PI5B_BYTES=251659776
    MGMT_RESULT="$work/after" make GUEST_OS=none test-installer-usb

For the [full inputs](../usb-full/) switch BOOT_DISKS and BOOT_RECEIPT
to the 8 and 16 GB provision and unset PC99_BYTES and PI5B_BYTES.
Repeat test-installer-usb with a fresh MGMT_RESULT.

Separately use [small raw images](../usb-installer/) of 69206016
and 100663296 bytes, USB_KERNEL, USB_MODULE, MGMT_DEPS and the
[compact pair](../usb-ssh/) for the legacy console and SSH paths.

    make GUEST_OS=none test-media-writer
    MGMT_RESULT="$work/management" make GUEST_OS=none test-management-usb
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Harness regressions

The fixed two-second send in test-media-writer arrived before the prompt
in the [nonblank trial](raw/nonblank.log.gz). The writer discarded it
and the timeout returned 124. The harness now waits for the prompt or
writer exit within the original QEMU timeout. All [eight scenarios](syncraw/results.jsonl)
passed, including an injected body flush failure and byte comparisons.
The old management test expected cancellation on a non-terminal. Its
[first run](managed.gz) failed because the writer now refuses before
prompting. The new assertions distinguish that refusal from a wrong
serial entered at the prompt.

## Results on the patched writer

Both the [smaller pair](after/result.json) and [8 and 16 GB pair](full/result.json)
passed under QEMU 10.2.1 KVM. See [queued response](full/queued.gz),
[fresh PC confirmation](full/pc99.gz) and [fresh Pi confirmation](full/pi5b.gz).
The [legacy management rerun](managed2/result.json) also passed for both
small disks. Final host checks passed with 718 Rust library tests and
195 ignored. Management tests passed 18 with 24 ignored by default.
The explicit integration runs above have separate logs and return codes.

The full run exported private media after validation. Only the
[digests](full/SHA256SUMS) and test records are published. Following
[console instructions](../usb-boot/) and [debug export setup](../usb-pressure/),
the same image passed [offline display](display/result.json) and
[SSH debug](debug/result.json) reboots. Visual review confirmed
[offline mode, both board choices](display/menu.png) and
[Pi selection with no 16 GB target](display/selection.png). The latter
refused to proceed. SSH debug used the pinned private host identity,
no writable disks and an emulated serial adapter. The writer creates
diagnostic media only. No resident SSH service on those target disks,
Pi execution, power-loss guarantee or physical qualification follows.
