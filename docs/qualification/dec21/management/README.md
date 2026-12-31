# Administrative SSH for installation and runtime

[Criteria](../../acceptance.md#dedicated-ssh-management-environment-467) ·
[Trust boundary](../../../TCB.md#dedicated-management-guest) ·
[Harness](../../../../xtask/tests/management.rs) ·
[Issue 467](https://github.com/jordanhubbard/agentos/issues/467)

## Where the shell runs

An operator gets a full UID 0 BusyBox shell **on a dedicated Linux
management VM**. It is diskless and runs on the service host. The
target can shut down, reboot or stop responding while SSH stays up.
The installer, seL4 and tenant guests have no management passwords,
host keys, SSH server or route to the operator. One management VM
handles one role on one machine. The harness destroys it between roles.
QEMU connects the target's existing diagnostic output to a named
virtio console in the management VM. Only the ARM virt runtime role
also connects a second private command UART. QMP and host filesystems
are never forwarded to the shell.

|Role|Target and observation|Operator authority tested|
|---|---|---|
|installer|x86 OVMF EFI writer, disposable 8 GB PC99 disk|Live scan, body write, verification and final result|
|runtime|Same disk, cold boot under Q35 TCG with EPYC-Milan-v2 and a debug tap at 0x3f8|Read the root task, IPC and survivor diagnostics|
|arm-installer|AArch64 AAVMF EFI writer, disposable 16 GB Pi 5 disk|Observe installation and readback|
|arm-runtime|Cortex-A57 virt, U-Boot from port-boot.bin and read-only port.raw|Query admission, start and stop a worker and monitor counters|

The HP has no known onboard serial port. The QEMU tap cannot be
assumed to exist on it. ARM virt media and the Pi 5 disk are distinct.
No physical management path, direct SSH to the target, continuous
health telemetry from a parked root task, hardware debugger, tenant
shell, or boot of Pi firmware was demonstrated. The writer produces
diagnostic disks. It is unsafe for unattended use on real equipment.

## Run on a private Linux x86-64 host

Use [the recorded Ubuntu versions](versions.txt) with KVM access, TCG
for both target CPUs, Rust, static glibc headers, cpio, zstd, OpenSSH,
util-linux script, GNU Make and local scratch under /var/tmp. Reserve
at least 30 GB. Use the [private writer and firmware](../admission-efi/README.md)
and the [ARM qualification inputs](../archive-lab/README.md). Set
MGMT_ARM to the absolute folder containing port.raw and port-boot.bin
from the matching admission lab. Their pins are in
[admission.sha256](../../../../boards/qemu-aarch64/admission.sha256).
Keep all private artifacts outside Git. The dependency build uses
the host's static BusyBox, loader and listed runtime libraries.

```sh
set -eu
repo=$PWD
proof="$repo/docs/qualification/dec21/management"
tools="$repo/_build/evidence/uefi-admission-3ekKwy"
work=$(mktemp -d /var/tmp/aos-admin.XXXXXXXX)
export MGMT_WRITER="$tools/install/install.img.zst"
export MGMT_DEPS="$work/dep" MGMT_RESULT="$work/results"
: "${MGMT_ARM:?supply the verified admission directory}"
(
  cd "$work"
  apt-get download linux-image-7.0.0-48-generic=7.0.0-48.48 dropbear-bin=2025.89-1 libtomcrypt1=1.18.2+dfsg-7build2 libtommath1=1.3.0-1build1
  sha256sum --strict -c "$proof/deps.sha256"
  for file in ./*.deb; do dpkg-deb -x "$file" dep; done
  dpkg-deb -x "$tools/deps/qemu-efi-aarch64_2025.11-3ubuntu7.4_all.deb" dep
  sha256sum --strict -c "$proof/../installer/firmware.sha256"
)
make qualification-management
cat "$MGMT_RESULT/result.json"
```

The harness accepts only the pinned writer. It creates fresh regular
files with enrollment records. It accepts no target device paths. It
checks both entire disk hashes and rechecks PC99 after runtime. Each
SSH probe has an eight-second timeout. The suite has a 650-second
outer bound. A result marked incomplete is a failure. Both QEMUs
use parent-death signals and normal exit waits for reaping. A hard
kill may leave private scratch. Inspect and retire the exact abandoned
directory after verifying no remaining users. The temporary rootfs
and initrd contain the management host secret.

## Operate a single role

The Linux launcher needs memfd sealing and /proc/self/fd. Reserve
additional RAM for snapshots of the kernel and initrd, each limited
to 128 MiB. It hashes the sealed copies and passes those same bytes
to QEMU. Keep the working directory private and stable through launch.
Do not directly boot an image from a failed or retired enrollment.
After an uncertain launch check for surviving QEMU processes, stop
the old session, rebuild in a fresh directory and pin the new host key.
See [the substitution regression](../../dec25/management-seal/README.md).

Use a trusted, dedicated public key and a new output directory for each
session. In the same build environment, start the manager first.
Choose a free unprivileged port. The following example is for runtime.
Use a separate shell to operate the target and SSH client.
Each new image authorizes **one launch attempt**. Use a fresh
MGMT_OUT directory for every subsequent session, including after
a failed QEMU start. Older images without the enrollment record
must be rebuilt from approved inputs. See the
[relaunch and recovery tests](../../dec25/management-replay/README.md).

```sh
export MGMT_STAGE=runtime MGMT_OUT="$work/pc-admin" MGMT_PORT=22281
export MGMT_PUB="$HOME/.ssh/agentos-runtime.pub"
make management-image
printf '[127.0.0.1]:%s %s\n' "$MGMT_PORT" "$(cat "$MGMT_OUT/host.pub")" > "$work/known_hosts"
make management-run
```

The management QEMU binds only IPv4 loopback. From another machine
use an authenticated SSH local forward to this loopback address on
the service host. Verify the service host independently and transport
the generated host public key through a trusted channel. Preserve the
same local port or update the known-hosts entry accordingly. Never
accept a replacement key on first contact during a session.

Use the corresponding target arguments from run_stage in the harness.
For a manually launched target substitute the absolute manager socket
paths. For EFI use a socket chardev connected to MGMT_OUT/channel as
the serial console. For PC99 connect the debugcon tap there. ARM virt
uses that socket for the first PL011 and MGMT_OUT/control for the
second. Attach only the reviewed emulator images. Keep the control
socket private. Start the target after authenticating the manager.

```sh
ssh -F /dev/null -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes \
  -o UserKnownHostsFile="$work/known_hosts" -i "${MGMT_PUB%.pub}" \
  -p "$MGMT_PORT" root@127.0.0.1
```

In the shell, inspect /etc/stage, /proc, /run/target and /run/previous.
Use `tail -F /run/target | cat -v` for untrusted console output.
For byte-level inspection, use `od -An -tx1 /run/target`. Avoid
displaying raw console bytes on a terminal. The collector rotates
on the first byte past 1 MiB and retains one previous segment.
In builds with [capture accounting](../../dec26/management-capture/),
read `cat /run/capture.json` to check for overwritten history. If
the report is absent, treat the offset as unknown. A silent connection
cannot distinguish a hung board from a disconnected cable.
To export the retained bytes and offsets in one SSH command, use
[`aos-capture`](../../dec26/management-snapshot/) from a build with
snapshot support. Disable the PTY and redirect output to a private file.
Builds with the [collector check](../../dec31/collector-stop/) require
a fresh local reply before returning a snapshot. On a refusal retain the
previous cursor and follow the [recovery procedure](../../runbook.md#ssh-during-installation-and-after-boot).
Direct reads of /run/target bypass that check.
For repeated reads, [management-read](../../dec26/management-resume/)
can resume from a saved frame and report gaps after rotation.

For arm-runtime only, on a fresh boot after UART readiness, use
`aos-node 1 status`. Use exactly one operator and the next sequence
for each valid frame, including a policy denial. The
[protocol](../../../../kernel/agentos-root-task/include/contracts/arm_port.h)
defines the last sequence and refusal rules. A timeout leaves the
outcome unknown. Do not retry a start automatically.

Removing /root/.ssh/authorized_keys blocks new sessions in that VM.
Existing shells remain privileged and the original initrd retains the
old public key. End the VM, quarantine any uncertain target, revoke
external access and build a new image with fresh keys before reuse.
The launcher consumes MGMT_OUT/enrollment before starting QEMU.
Never restore that file or a backup of the image directory. The
trusted host can bypass this check by booting an initrd directly.
Keep the host's authentication log and the console records private.
Logins are recorded, shell commands are not individually audited.
Never distribute an enrolled initrd. The Linux kernel and BusyBox are
GPLv2 components, Dropbear uses MIT-style terms and bundled libraries
have separate terms. Retain package notices, corresponding sources
and build instructions before any redistribution. These tests are local.

## Measured run

The [final four-role run](run/result.json) took 125.53 seconds including
two installations and full disk checks. [ARM installation](run/arm-installer.json),
[ARM control](run/arm-runtime.json), [PC installation](run/installer.json)
and [installed PC runtime](run/runtime.json) each had a separate boot
ID, pinned host key, operator key and successful root terminal.
All four rejected an incorrect host pin, a different operator key and
a new session after removing authorization. [ARM frames](run/node.jsonl)
show the wrong epoch refused, successful start, progress from 2200 to
6018 and a frozen value of 9386 after stop. A replay returned 129 with
zero counters. The ARM serial trace includes the eviction. The x86
survivor completed 32 calls. Console and authentication excerpts in
[run](run) display control bytes as text and trim trailing whitespace.
Some failed host identity checks appear as pre-authentication resets.
QEMU warned about unavailable EPYC CPU features under TCG.

[Earlier attempts](iterations.txt) record a missing /dev/pts directory,
memory pressure at 384 MiB and three failed terminal attempts. The final
VM uses 1 GiB and the client has a controlling terminal. The first
successful two-role test took 51.41 seconds. The following three-role
test added ARM control and a fourth role added the ARM writer. A file
with two public keys including an unterminated final key was refused
before creating an image. A [wrong writer hash](refusal.json) also
failed before boot. [Tests](checks.txt) include cargo test and the
separately selected integration scenario. The SATA test also ran
separately through make qualification-desktop-write.
