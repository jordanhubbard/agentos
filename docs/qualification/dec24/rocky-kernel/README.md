# Rocky kernel selection on the VMX EFI disk (#494)

This test uses disposable disks. It extends the [Rocky 9.9 EFI
session](../efi-transfer/README.md) on nested Intel VMX. The candidate
is 5.14.0-741.38.1.el9_9.x86_64 and the installer supplies
5.14.0-741.22.1.el9_9.x86_64. These are specific test versions.
The trial changes the guest kernel and initramfs. It keeps one GRUB
binary with two fixed choices. It cannot establish an upgrade of
GRUB itself, Secure Boot, remote attestation, AMD support or physical
installation readiness.

## Inputs and reproduction

Use the [Intel prerequisites](../../runbook.md#intel-installed-distribution-tests)
and [EFI build dependencies](../disk-efi/README.md). Keep the run private.
The harness creates raw disk files with a test SSH account. Never point it at
a device or publish the disk. Run from a local checkout with the qualification
Cargo.lock. Do not set AOS_TEST_EFI_MOVE or AOS_ROCKY_STAGE.

[Rocky BaseOS](https://dl.rockylinux.org/pub/rocky/9/BaseOS/x86_64/os/Packages/k/)
provided the four packages in the [pin file](../../../../xtask/src/qualification/rocky-kernel.sha256).
[Host verification](signatures.txt) used rpmkeys 6.0.1 with a private
database and the installed Rocky 9 release key. Its fingerprint matched
[Rocky's published key](https://rockylinux.org/resources/gpg-key-info).
The mirror may rotate older RPMs. Preserve a verified cache and fail
closed if a pinned artifact becomes unavailable.

```sh
set -eu
export TMPDIR=/var/tmp
export AOS_TEST_ROCKY_KERNEL=$(mktemp -d)
pins=$PWD/xtask/src/qualification/rocky-kernel.sha256
while read -r digest file
do
    curl --proto '=https' --fail --location --max-time 120 \
        "https://dl.rockylinux.org/pub/rocky/9/BaseOS/x86_64/os/Packages/k/$file" \
        -o "$AOS_TEST_ROCKY_KERNEL/$file"
done < "$pins"
(cd "$AOS_TEST_ROCKY_KERNEL" && sha256sum -c "$pins")
timeout -k 20 5400 make qualification-rocky-efi-session
```

## Boundaries

The host reads pinned packages into a private staging directory and
checks the bytes read back from the offline ext4 partition. The first
boot pins the SSH server identity from disk. Each subsequent boot must
preserve that identity, root UUID and machine ID while changing the boot
ID. Check the kernel independently in the early console and via SSH.
Require the guest to verify the RPMs and install both versions side by
side. Trial selection switches on a nonempty guest-owned file in /boot.
A missing pair must be refused before creating that file. The restart
must boot the candidate before requesting rollback. The last boot must
return to the previous kernel with the candidate still installed.
Every authenticated stage requires an observed S5 shutdown. A failed
trial is disposable. This procedure depends on a working guest for the
rollback request and has no automatic watchdog fallback.

## Early failures

A first compile exposed a private Rust helper called from its parent.
After correcting visibility the [pilot](pilot.json) and [instrumented
repeat](short.json) both reached the original kernel and completed the
package hash and signature checks ([first transcript](pilot.txt),
[second transcript](short.txt)). Neither completed kernel installation.
An OpenSSH key exchange warning appeared on stderr, even though the
authenticated session had returned all eight verification lines.

The shared SSH probe limited every command to 45 s. A separate copy
of the first failed partition needed journal replay to read allocation
maps. After replay only the old kernel was in /boot, both module
directories existed and the RPM log ended during installation.
This supports an interrupted install. The failed disk never served
as input to a retry. The [updated implementation](source.sha256)
uses the existing 900 s stage deadline for the installation command
alone and reports the process status on error. Ordinary SSH probes
still use the shorter of 45 s and their remaining time.

## Console failure after upgrade

The [first longer attempt](assisted.sha256) installed the RPMs and
rebooted into the new kernel. Early PCI discovery and a running SSH
server did not establish the required console login. With the test
paused waiting for a prompt, a separate SSH connection on its loopback
port used the same pinned server key and ephemeral client key.
[Diagnostic output](console-diagnostic.txt) records uname, the active
console, device nodes, loaded modules, the serial getty status, the
matching modules from lsinitrd and the selector. The candidate initrd
contained virtio_blk and virtio_net but lacked virtio_console. The
module loaded later and hvc0 existed, but serial-getty@hvc0 was inactive.
It was disabled and became active after a manual start. The harness
then saw the login prompt. This attempt cannot qualify unattended boot.

The next build sets force_drivers for virtio_console before RPM installation,
requires the driver in the generated initramfs, and explicitly enables
serial-getty@hvc0 on the test disk. These are guest configuration changes
for installation and console monitoring. This experiment says nothing
about migration of the installed x86 guest.

## December 24 results

The [assisted run](assisted.json) completed after intervention.
Its [events](assisted.jsonl) and [transcript](assisted.txt) show the
candidate and old kernel, with three S5 reports. The success flag does
not reflect the manual login service start. Keep this run excluded from
unattended acceptance.

The [unattended run](automatic.json) completed in 1,393.141 s on
ba5b865f5f plus the [source overlay](source.sha256). The initial
installer ran in QEMU KVM. Four different nested Intel VMX launches
used the same private disk. A login probe preceded three authenticated
sessions. [Events](automatic.jsonl) retain stage durations, EFI checks,
four QEMU process IDs and three guest identity tuples. [Console and
SSH excerpts](automatic.txt) show the following results.

|Authenticated stage|Running kernel build|Stage duration|Observed outcome|
|---|---|---:|---|
|Install|741.22.1|666.325 s|Four signed RPMs, both kernels, console module present, missing pair refused, S5|
|Restart|741.38.1|201.721 s|Candidate booted, selector removed, S5|
|Rollback|741.22.1|200.834 s|Original kernel booted, candidate remains installed, S5|

All three sessions passed network, package and persistence checks.
The machine ID and root UUID were stable and boot IDs differed.
Stage durations include launch, authentication, checks and shutdown.
The missing-pair test refuses selection before reboot. It does not
exercise automatic rollback from an unbootable selected kernel.
The guest owner can change its own code, boot selection and reports.

[Host checks](host.txt) included altered and indirect package inputs,
incomplete signature evidence, missing console-driver proof and
inconsistent guest versions. The main test binary passed 392 with one
ignored. The [gate](gate.txt) recorded 25 ARM, 10 generic x86 and
10 RISC-V verdicts with checkout prefixes removed. Separate from the
VMX trial, reproduce these checks with the pinned lockfile and SDK.

```sh
unset AOS_TEST_ROCKY_KERNEL
cargo test --locked --offline -p xtask
make test-host policy-check
make gate
```
