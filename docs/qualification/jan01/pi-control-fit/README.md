# Fit and rotate the private Pi control installer

[Checks](criteria.txt) · [Base setup](../pi-control-ssh/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

Use this on a trusted x86-64 KVM development host to create a private
Linux management disk for the PC99 display diagnostic and Pi 5B UART
control profile. Synthetic sizes below are for QEMU. The setup machine
has full administrative SSH access. **Keep its disk and credentials
private.** The Pi UART is unauthenticated, including bootloader access.
Use only an isolated, trusted cable. Neither destination includes SSH.

## Reproduce

Follow the [base setup](../pi-control-ssh/) through the environment
exports. Set MGMT_ARM to the trusted directory with the two Arm virt
[admission files](../../../../boards/qemu-aarch64/admission.sha256).
Use GNU mtools, sgdisk, sfdisk, QEMU, OpenSSH, script and a private
filesystem. These commands operate on files. Keep the check directories
independent of the exported images. Each enrollment generates a new
operator key pair and an independent host key.

    set -eu
    umask 077
    export MGMT_ARM
    work=$(mktemp -d)
    for gen in previous current; do
        INSTALLER_PRIVATE_EXPORT="$work/$gen" MGMT_RESULT="$work/$gen-check" \
            make GUEST_OS=none enroll-pi-control
    done
    export PREVIOUS_OUT="$work/previous" INSTALLER_OUT="$work/current"
    export PREVIOUS_SHA256=$(awk '/installer.raw$/{print $1}' "$work/previous-check/SHA256SUMS")
    export PREVIOUS_HOST_SHA256=$(awk '/host.pub$/{print $1}' "$work/previous-check/SHA256SUMS")
    export INSTALLER_SHA256=$(awk '/installer.raw$/{print $1}' "$work/current-check/SHA256SUMS")
    export INSTALLER_HOST_SHA256=$(awk '/host.pub$/{print $1}' "$work/current-check/SHA256SUMS")
    export SETUP_BYTES=201327104 SSH_SETUP_RAW="$work/control.raw"
    MGMT_RESULT="$work/rotation" make GUEST_OS=none fit-pi-control-ssh
    export SSH_SETUP_SHA256=$(jq -er .installer_sha256 "$work/rotation/result.json")
    export PC99_SHA256=$(jq -er .disks.pc99.sha256 "$work/current-check/result.json")
    export PI5B_SHA256=$(jq -er .disks.pi5b.sha256 "$work/current-check/result.json")
    MGMT_RESULT="$work/write" make GUEST_OS=none test-fitted-pi-control

Treat the operator file as a root credential. Pin the server independently
using host.pub and its trusted digest. Removing authorized_keys blocks new
logins during this boot only. End live sessions and retire all prior disk
copies and keys. Rebooting old media restores old authority. See the
[operator guidance](../ssh-access/OPERATOR.md) for the client.

## Results

The first enrollment attempt [failed](previous.gz) because mmd was
absent from PATH. With GNU mtools 4.0.49 both [previous](previous-2.json)
and [current](current-2.json) enrollments installed the same disks.
The [rotation](rotation.json) checked the previous image and two boots
of the fitted replacement. Each boot had a distinct boot ID, provided
a root PTY and refused the other operator, the other server pin, reverse
forwarding and fresh login after RAM revocation. The [replacement](replacement-uart.gz)
and [cold boot](cold-uart.gz) each captured 3,029 bytes over SSH matching
the independent Arm virt UART. This was a separate emulator target.

A fourth boot of the manager used the [same fitted digest](SHA256SUMS),
with two scratch USB targets. [Access](access.json), warning and
confirmation checks, [both target digests](result.json) and the
[separate PC display](display.json) passed. The write receipt's
cold_restart flag describes the target test. The two manager boots
are recorded separately. Neither the Pi payload nor physical hardware ran.

Expected Make status 2 cases include the disposable test with an export
path [before](forbidden.gz) and [after](guard.gz), the [ordinary fitter](mismatch.gz)
on control media with no published disk, and [substitution](badpin.gz)
of the unfitted digest for the fitted digest. These checks used fresh
result paths. [Host](host.gz) passed including 746 focused tests with
212 ignored. [Management](management.gz) passed 46 with 73 ignored.
Only public receipts are retained. Reproduction creates fresh credentials.
