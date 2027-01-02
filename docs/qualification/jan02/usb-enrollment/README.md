# Use private installer enrollment for an Arm diagnostic

[Criteria](criteria.txt) · [Base](base) · [Client](../../../../xtask/src/bin/agentos-place.rs) · [Previous inventory contract](../../jan01/usb-placement/)

The Linux operator can use the same private directory and independently
retained host.pub SHA-256 for both clients. This removes the need to
construct a second known_hosts file and JSON inventory for one manager.
Only option 5 supplies the USB job helper. The operator still has full
root access to a separate Linux machine. Isolate the unauthenticated
debug cable, management network and bootloader.

## Operator procedure for the isolated lab

Build with `make GUEST_OS=none management-client`. Both binaries under
_build/tools can run outside the checkout with the host libraries,
OpenSSH and GNU timeout on a trusted PATH. Use a private absolute
canonical directory containing operator and host.pub, with trusted
ancestors and owner. OpenSSH reopens the operator path. Keep the pin
separate from untrusted media. Set MGMT_ENROLLMENT to the private current
directory and MGMT_HOST_SHA256 to the full file digest. Unset MGMT_POOL.
For a QEMU SSH forward set MGMT_LOOPBACK_PORT to its port. Omitting
that variable selects 10.0.2.15 port 22 on a dedicated link.

    set -eu
    umask 077
    export PATH=/usr/bin:/bin
    unset MGMT_POOL
    export MGMT_ENROLLMENT MGMT_HOST_SHA256 MGMT_LOOPBACK_PORT
    MGMT_MANAGER=$("$tools/agentos-ssh" --loopback "$MGMT_LOOPBACK_PORT" \
        "$MGMT_ENROLLMENT" "$MGMT_HOST_SHA256" status)
    export MGMT_MANAGER MGMT_USB_SERIAL=AOS-LAB
    export MGMT_JOURNAL MGMT_REQUEST

Use the absolute tools directory for tools. Confirm the returned boot UUID,
serial and target independently before authorizing the job. Use a private
local journal directory with locking and O_TMPFILE support. Save the tuple
and a fresh 32-digit lowercase hexadecimal request outside the VM. Follow
the [adapter and target procedure](../../jan01/usb-progress/) before
running `"$tools/agentos-place" usb-progress` once. The harness starts
the Arm VM when the manager waits for the target. A successful job
includes six replies and retirement.

After loss of the client response use usb-reconcile with the original
tuple, journal and boot. Never resubmit on uncertainty. If reconciliation
fails, fence independently before reuse. usb-history reads completed
records offline. The original MGMT_POOL interface and version 2 journal
remain compatible. A single enrollment reports one member.

## Reproduction

Use the [control menu prerequisites](../../jan01/control-menu/) and
PRIMARY_OUT with the pinned Arm virt and Pi images. Use a fresh private
directory for work and the exact [answers](answers). Never publish the
resulting setup disk or key directory.

    export SSH_MENU_OUT="$work/menu"
    make GUEST_OS=none install-media <docs/qualification/jan02/usb-enrollment/answers
    result="$SSH_MENU_OUT/result.json"
    export SETUP_BYTES=201327104 INSTALLER_OUT="$SSH_MENU_OUT/current"
    export INSTALLER_SHA256=$(jq -er .base_sha256 "$result")
    export INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$result")
    export SSH_SETUP_RAW="$SSH_MENU_OUT/ssh-setup.raw"
    export SSH_SETUP_SHA256=$(jq -er .sha256 "$result")
    for name in enrolled submit interrupted; do
        MGMT_RESULT="$work/$name" make GUEST_OS=none test-control-usb-"$name"
    done
    make GUEST_OS=none management-client test-management-ssh test-management-place
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$work/host"

## Observations

The [build](build.gz) ran on CPUs 0–7. It began before the host client
refactor was finished. No target files changed. The three subsequent
QEMU tests on CPUs 8,10,12,14 used the final client source and checked
the [same fitted setup and host pins](media.json). The PC ran Linux
under KVM. Its virtual FTDI adapter connected to the primary UART of
a separate QEMU Arm virt machine. The Pi disk was checked as data.

| Mode | Members | Worker before → after | Result |
|---|---:|---:|---|
| [Enrollment](enrolled/run.gz) | 1 | 710 → 6172 | [Submitted](enrolled/submitted.json) and [reconciled](enrolled/reconciled.json) |
| [Inventory](submit/run.gz) | 2 | 899 → 7765 | [Reconciled](submit/reconciled.json) |
| [Inventory with journal lock](interrupted/run.gz) | 2 | 592 → 11524 | [Publication failed](interrupted/interruption.txt), [recovered](interrupted/reconciled.json) |

Every run checked the six wire replies, one retirement and offline history.
The first also refused mixed inventory, missing pin or directory, changed
digest, zero port and stale manager before reservation. The lock injection
ran only with the existing inventory. The stripped placement binary copied
outside the tree reproduced all three histories using env -i with PATH,
MGMT_MANAGER, MGMT_REQUEST, MGMT_USB_SERIAL and MGMT_JOURNAL. Full JSON
matched after jq -S sorting. [Summary](offline.txt) lists boot, before,
after, sequence and retirement.

[Client tests](clients.gz) passed 5 console and 16 placement cases including
temporary pin file lifetime. [Management](regression.gz) passed 87 with
108 ignored. The [host suite](suite.gz) passed with 767 xtask tests and
219 ignored. The earlier focused, management and host exit codes precede
the final endpoint factoring. [Tool versions and binaries](versions).

The default link address has unit coverage only. These tests establish
neither physical USB support nor Pi execution, installed SSH on the
diagnostic disks, HP workload admission or multi-host scheduling.
