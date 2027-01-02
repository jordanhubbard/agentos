# Read back and boot an SSH setup copy

[Scope](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Control setup](../control-menu/) · [Writer](../../../../tools/media-writer/writer.c)

Run on a trusted Linux x86-64 KVM host. This exercises a disposable
201327104-byte setup image with test credentials. Never supply a device
or production key. Use private local directories and keep the original
setup and operator materials separate. The setup manager grants root.
The Pi debug UART grants control without login. Keep that cable isolated.

## Reproduction

Follow [option 5](../control-menu/) with the recorded plan, a pinned
primary pair and the compact profile. Keep the same MGMT_ARM, MGMT_DEPS,
USB_MODULE and PAIR_INPUT. Set USB_KERNEL to the matching Linux kernel
from the [readback inputs](../media-readback/inputs). Use the original
trusted build receipt kept separately from the copy under test. Verify
the pins independently if transferring between hosts.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export USB_KERNEL USB_MODULE MGMT_DEPS MGMT_ARM PAIR_INPUT
    export SSH_MENU_OUT="$(mktemp -d)/control"
    make GUEST_OS=none install-media <docs/qualification/jan01/control-menu/plan
    file="$SSH_MENU_OUT/result.json"
    jq -e '.passed and .pi_uart_control and .setup_bytes == 201327104' "$file"
    export SSH_SETUP_RAW="$SSH_MENU_OUT/ssh-setup.raw"
    export INSTALLER_OUT="$SSH_MENU_OUT/current"
    export SSH_SETUP_SHA256=$(jq -er .sha256 "$file")
    export INSTALLER_SHA256=$(jq -er .base_sha256 "$file")
    export INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$file")
    make GUEST_OS=none test-control-usb-readback

Only a new regular file is attached for writing. The readback boots
exclude the source from the initrd. They use read-only USB storage
and check the file hash again after shutdown. The gateway test stages
the good copy, validates its fit against the separately pinned base,
then boots it and checks the SSH console against Arm virt. Normal exit
removes the test copies. A killed host or process can leave sensitive
files under the printed evidence directory. Protect that directory and
the original enrollment throughout.

## Run on 7033bb380 with the Make change

The first launch used an incompatible timeout command and stopped before
building. GNU /usr/bin/timeout and CPUs 8,10,12,14 were used for the
[option 5 build](setup.json) and positive run. [Four checks](results.jsonl)
passed. [Write](control.txt) and [independent readback](readback-control.txt)
matched the fitted digest. The [readback initrd inventory](readback-files.txt)
was taken during the damaged case. The verifier rejected the
[changed final byte](readback-damaged.txt). The [debug session](debug.json)
matched the original host and installer pins with zero writable disks.

[Negative runs](refusals.txt) substituted the host digest for the image
digest before launch, then separately used the previous enrollment's host
pin with the correct fitted disk. That run reached three checks and failed
at host.pub validation before gateway boot. A FIFO and symlink were also
refused before initrd construction. No temporary disk or initrd remained
after either gateway outcome.

The historical count check expected 17 and failed. The original Make
recipe includes the changed-source case. All [18 distinct cases](writer.jsonl)
passed with test-media-writer and the [small inputs](../media-readback/inputs).
The host suite passed including 752 xtask library tests, 213 ignored.
No target code changed. These are synthetic capacities, a KVM setup
manager and an independent Arm virt console. Physical USB reliability,
Pi execution and installed target SSH remain unverified.
