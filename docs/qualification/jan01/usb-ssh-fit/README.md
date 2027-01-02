# Fitted SSH setup media and operator replacement

[Criteria](criteria.txt) · [Boot checks](../../../../xtask/tests/management/ssh_fit.rs) ·
[Physical acceptance](https://github.com/jordanhubbard/agentos/issues/468)

This private x86-64 UEFI USB image boots the Linux installer and remote
console manager. Its SSH operator has a full administrative shell. It
prepares separate PC99 and Pi 5B diagnostic drives and can monitor a
separate target through a USB serial adapter. A dedicated management
machine must stay powered on for that service. The manager cannot stay
available on the HP while the same HP boots another operating system.
The two diagnostic drives contain no management credentials. Physical
USB, Ethernet, early boot, Pi execution and post-install isolation remain
unqualified. The [keyboard-only transfer](../usb-transfer/) remains
separate and has no SSH enrollment.

## What persists

**Control access to every copy of the private raw disk.** It contains
the server private key and the authorized operator public key. The
operator private key stays in the enrollment directory on the trusted
host. Treat both as privileged. Do not redistribute the disk, attach it
to a shared network or include any private material in test evidence.

The same fitted image booted twice with the same pinned server and
authorized operator. Each boot produced a different Linux boot ID and a
fresh RAM filesystem. Removing authorized_keys denied a new connection
during that boot. Starting again from the unchanged image restored access.
Active connections and other copies are outside that removal. For key
rotation build a replacement, update the trusted pin out of band, retire
the previous image and isolate any machines still booting it. A rollback
to the prior disk restores its old authority. These tests cannot prove
retirement of all copies or prevent rollback.

## Reproduce in QEMU

Use the [full installer prerequisites](../../dec31/usb-boot/) plus
[Arm virt lab inputs](../../dec31/usb-gateway/), sgdisk, sfdisk, cmp,
OpenSSH and util-linux script. Use private trusted Linux storage with
hard links and short paths. Set BOOT_DISKS, BOOT_RECEIPT, MGMT_DEPS,
USB_MODULE, MGMT_ARM and MGMT_PROFILE=compact. Use only disposable test
keys and files. Create two enrollments with this procedure, keeping the
first as previous. Each runs the SSH writer on two QEMU USB disks.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    unset PC99_BYTES PI5B_BYTES INSTALLER_PRIVATE_EXPORT
    work=$(mktemp -d)
    for gen in previous current; do
        INSTALLER_PRIVATE_EXPORT="$work/$gen" MGMT_RESULT="$work/$gen-check" \
            make GUEST_OS=none test-installer-usb || exit 1
    done

Use independent pins from those trusted check directories. Never derive
the expected digest from the disk or directory under test. The code
assumes trustworthy local tooling, operator storage and file ownership.

    export PREVIOUS_OUT="$work/previous" INSTALLER_OUT="$work/current"
    export PREVIOUS_SHA256=$(awk '/installer.raw$/{print $1}' "$work/previous-check/SHA256SUMS")
    export PREVIOUS_HOST_SHA256=$(awk '/host.pub$/{print $1}' "$work/previous-check/SHA256SUMS")
    export INSTALLER_SHA256=$(awk '/installer.raw$/{print $1}' "$work/current-check/SHA256SUMS")
    export INSTALLER_HOST_SHA256=$(awk '/host.pub$/{print $1}' "$work/current-check/SHA256SUMS")
    export SETUP_BYTES=1000000000 SSH_SETUP_RAW="$work/ssh-setup.raw"
    MGMT_RESULT="$work/rotation" make GUEST_OS=none fit-installer-ssh
    export SSH_SETUP_SHA256=$(jq -er 'select(.passed).installer_sha256' "$work/rotation/result.json")
    MGMT_RESULT="$work/debug" make GUEST_OS=none test-installer-fitted-debug

SETUP_BYTES is the size of a simulated setup drive. For any actual
deployment first measure the setup drive and both target capacities.
Follow [specific authorization and recovery requirements](../../../../tools/media-writer/)
before writing anything. The fit command creates a new regular file
only, in an owner-private directory. It builds fresh GPTs and compares
the entire copied EFI partition against the original. New GPT IDs change
the file digest. Requalification needs scratch space for the entire
fitted disk. A failed directory sync after publication may leave a file.

For the independent writer test, use the exact direct_lab function in
[the Ethernet lab](../../dec31/usb-direct/). It creates only a private
network namespace with loopback and an isolated TAP. Its setup uses
sudo, then drops privileges before starting Cargo, QEMU and SSH. Do not
attach a bridge, a real device or a physical interface. The fitted writer
check defaults to 8 and 16 GB. For other exact capacities, use the
[custom target rehearsal](../ssh-sized/) and pass both sizes through
the isolated environment at every write test.

    export PC99_SHA256=$(jq -er .disks.pc99.sha256 "$work/current-check/result.json")
    export PI5B_SHA256=$(jq -er .disks.pi5b.sha256 "$work/current-check/result.json")
    MGMT_RESULT="$work/write" direct_lab PC99_SHA256="$PC99_SHA256" \
        PI5B_SHA256="$PI5B_SHA256" SSH_SETUP_RAW="$SSH_SETUP_RAW" \
        SSH_SETUP_SHA256="$SSH_SETUP_SHA256" SETUP_BYTES="$SETUP_BYTES" \
        make GUEST_OS=none test-installer-fitted-write

The [operator instructions](../../dec31/usb-boot/) explain how to pin
the host and enter the administrative shell. The [console procedure](../../dec31/usb-monitor/)
describes collector startup, physical wiring limitations and offline audit.
A manager boot ID refers only to that Linux instance. UART comparison
proves delivery from a particular lab VM. An adapter serial and a console
message alone cannot establish target identity.

## Evidence

[Original full enrollment](build/result.json) ran both diagnostic writes
using the normal 128 MiB setup path. The [rotation](final/result.json)
used the [earlier enrollment](../../dec31/usb-fresh/debug/result.json)
as the previous manager. Its operator first succeeded there. The harness
required the other operator and the other host pin to fail on each boot,
as well as a refused reverse forward. Each authorized session had a PTY,
uid 0, the usb-menu role and write access to /root. Another SSH connection
read the exact boot ID written by that PTY. A new connection had to fail
after the key file was removed. The previous and replacement images
remained read-only. Boot IDs had to be unique. After both replacement
boots the independent Arm UART and pinned SSH capture matched byte for byte
at 3,029 bytes each. The two different boots need not emit identical bytes.

The [first pilot](pilot/result.json) rejected a terminal setup echo
before the expected ok line. An extra newline happened to work on
[one rotation](pilot2/result.json). A [fresh enrollment](echo/result.json)
reproduced the echo after that newline, withholding publication. The final
probe separates terminal execution from the receipt check. The
[duplicate operator case](reused-key-final/result.json) retained the
other image's valid host key but substituted the same operator credential
in both host directories. An unexpected successful login correctly
prevented publication. The test also refused incorrect source and host
pins and two identical enrollments before VM launch.

A [substituted fitted disk](swapped2/result.json) had a valid independent
hash and GPT layout but contained the previous enrollment. Comparing the
entire EFI partition with the expected source refused it. The first
refusal preserved only the cmp exit. The repeat names the failed comparison.
A [wrong fitted hash](bad-fit/result.json) failed before that check.
No negative case published an image. Tests assume private local directories
and trusted input pins. They cannot defend against tampering by the
operator account itself.

The [fitted debug run](debug/result.json) booted that exact published
image again with no writable target disks. The gateway used a QEMU
FTDI adapter and the Arm virt admission disk. The longer
[collector sequence](debug/sessions.json) checked three further boots
across two collector sessions. [Pressure measurements](debug/pressure.jsonl)
include the delayed reader gap, a 6 MiB burst and rejection of an altered
archive. The legacy [unfitted gateway](gateway/result.json) also passed.
The focused rotation test uses a single immediate capture per boot.
The existing long collector and detach checks remain in the gateway test.

Commands for the final component checks were

    cargo test --locked --offline -p xtask --test management
    cargo test --locked --offline -p xtask --test management -- \
        --ignored --exact local::fit_setup::corrupt_backup
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Management passed 29 tests with 42 ignored in its default invocation.
The separately invoked GPT regression and host suite passed, including
718 xtask library tests with 195 ignored. Logs and exit statuses are
paired by basename. The packed captures are untrusted terminal data.
No private key, raw media or unfiltered build output belongs here.
No target OS behavior was changed.

The [direct SSH writer](writes/result.json) passed in 116.19 seconds on
the [published fitted disk](writes/SHA256SUMS). This used an isolated
network namespace on the same host. Unprivileged network namespace setup
was unavailable, so the documented sudo helper created only the isolated
loopback and TAP before dropping privileges. [Link evidence](writes/link.json)
shows a failed new SSH connection during simulated carrier loss and a
successful reconnect to the same manager boot. This does not establish
TCP session continuity. The link recovered before writing. The queued
confirmation and ordinary cancellation were refused. Both confirmed
writes passed guest readback and independent host disk hashes. Only
file-backed QEMU USB targets were attached. The SSH setup size tested
was 1,000,000,000 bytes with exact PC and Pi target sizes of 8,000,000,000
and 16,000,000,000 bytes. Actual drive sizes remain unknown.
