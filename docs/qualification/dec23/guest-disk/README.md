# PCI disk persistence and write refusal

[Issue 471](https://github.com/jordanhubbard/agentos/issues/471).
On the Intel i9-14900KF Linux host, QEMU 10.2.1 with nested KVM ran
the agentOS Intel VMX firmware profile. Each distribution booted twice
through the [guest PCI model](../../pci.md). The two boots used distinct
QEMU processes, one virtual CPU and the same private 4 GiB disk.

|Image|Elapsed|Events|
|---|---:|---|
|[NixOS 26.05.16147.048a61b1bf7f](nixos-disk.json)|156.668 s|[PIDs, hashes and timing](nixos-disk.jsonl)|
|[Rocky Linux 9.9 Minimal](rocky-disk.json)|264.396 s|[PIDs, hashes and timing](rocky-disk.jsonl)|

Both guests returned `Operation not permitted` when attempting a direct
overwrite after the host reopened the disk read-only. The random guest
block matched the host and the second guest read. The host checked
4,294,967,296 bytes after each exit. Only the one guest block differed
from the staged image. The original pinned ISO remained unchanged.
The write goes into the private tail beyond the ISO and tests one
aligned transfer. The ISO prefix of that private copy is writable
during the first boot. This test cannot establish enforcement against
guest-kernel bypass of the Linux read-only flag, arbitrary write
patterns, power loss, physical storage or an installed system.

Use the [Intel prerequisites and pinned OVMF](../../runbook.md) with
an initialized SDK checkout per concurrent build. Supply
`NIXOS_MEDIA_ISO` and `ROCKY_MEDIA_ISO` as absolute paths to the
pinned ISO files. The test verifies their hashes. Each run creates
a new sparse disk and retains the full logs in the private evidence
directory. Run from the checkout root.

```sh
TMPDIR=/var/tmp timeout -k 20 2500 make qualification-nixos-disk
TMPDIR=/var/tmp timeout -k 20 2500 make qualification-rocky-disk
```

These [source hashes](overlay.sha256) cover the local test overlay on
2827e882fa before adding the separate root suite. The disk tests ran
under the Linux cleanup guardian with no remaining children.

## Rocky installed root

The [root suite](rocky-root.json) took 309.441 seconds. See the
[installation excerpt](installer.txt), [guest console](root1.txt)
and [source overlay](root-overlay.sha256). The stock installer completed
329 packages with no NIC. A fresh agentOS VMM mounted vda1 from the
installed disk and reached the expected Rocky Linux 9.9 login prompt.
Only the fresh, blank QEMU file was an installation target.

```sh
TMPDIR=/var/tmp timeout -k 20 2700 make qualification-rocky-root
```

The [Kickstart configuration](../../../../xtask/src/qualification/rocky-root.ks)
runs under a separate QEMU/KVM builder. See the
[Kickstart command reference](https://docs.redhat.com/en/documentation/red_hat_enterprise_linux/9/html/automatically_installing_rhel/kickstart-commands-and-options-reference_rhel-installer).
The only writable disk is created exclusively in the fresh directory.
The ISO and OEM configuration are read-only. After installer exit the
harness checks the partition bounds and uses debugfs on a sparse copy.
The subsequent agentOS boot supplies the pinned EFI Linux kernel and
initrd externally. No installation ISO or OEM media are attached to
that guest. This path does not test the disk bootloader.

A separate experiment used two copies of another clean install. The
[installer initrd](probe1.txt) and [locally generated initramfs](probe2.txt)
both reached login from the same root UUID. The kernel in /boot was
byte-identical to the installer kernel. The generated initramfs SHA-256
was `a3c03d023bbc12c8b2efe670361362078b2e36daef914c5ed51cd4ed330ffdf0`
for that experiment only. The Make suite uses the pinned installer
initrd. These prompts alone do not establish authentication.

## First installed sessions and failures

The [Rocky session trial](rocky-pty.json) used [this overlay](pty-overlay.sha256).
The second VMX instance authenticated against the Ed25519 public key
recovered from the first boot. [Terminal excerpts](rocky-pty.txt) show
the mounted disk, all three replies and the installed tree RPM. This
512.663 s trial ended after SSH logout and predates the upgrade and
poweroff assertions. A key lookup on a raw partition copy originally
failed on unreplayed metadata. Replay is restricted to the private copy.

The NixOS builder uses the [26.05.16147 release expressions](https://releases.nixos.org/nixos/26.05/nixos-26.05.16147.048a61b1bf7f/nixexprs.tar.xz)
and [declarative system](../../../../xtask/src/qualification/guest-configuration.nix).
It extracts the ISO store at this image's LBA 47862. A trial without a
namespace passwd entry failed building logrotate. An unsigned transfer
to the second store failed. The builder supplies namespace root and
signs the closure locally for the offline copy. The kernel and initrd
come from the installed system. See [their pins](../../../../guest-profiles/nixos-amd64-root.toml).
The 8 GiB ext4 root is unpartitioned. No GRUB installation is attempted.

* [Early runs](nix-trials.txt) include an initrd dependency warning,
  a timeout at a login prompt with the mount message suppressed and a
  successful login followed by failed scratch removal. Kernel loglevel 7
  exposed the mount. Cleanup restores owner permissions on private
  directories using file descriptors without following links.
* [An unsuccessful rerun](nix-orphans.json) removed scratch and still
  failed because the guardian reaped nine descendants. A process trace
  of Bubblewrap showed the inner PID 1 exiting after its launcher. The
  worker now collects namespace helpers during the build, checks their
  exit status and requires no children before launching QEMU. The
  independent guardian still fails on orphaned children.
* [First SSH attempt](nix-key-error.json) stopped before dialing.
  After journal replay on a private copy, debugfs showed zero-byte
  Ed25519 key files. The first abrupt stop can discard buffered writes.
  The session builder now installs a fresh host identity and pins its
  public half before boot. Client authorization mode is 0600.

The [clean root rerun](nixos-root.json) took 194.711 s on the same
Intel host. [Timing and console](nixos-root.txt) show the nine build
helpers collected, a read/write vda mount, switch-root and the
installed hostname. No descendants reached the guardian. The registered
536-path closure listing had SHA-256
`bdbaaafe9fc2d52bbd5a41eeaf01516e82d6455dc1ec7356781b631fec84c073`.
See the [tested source overlay](nixos-root-overlay.sha256). Booting
this root does not establish package upgrades or migration.

## Regression checks

The [management regression](management.json) ran in 133.48 s after
providing the [pinned management inputs](../../dec21/management/README.md)
and restoring tools/management to the test checkout. Two invocation
failures preceded it, first missing MGMT variables and then a missing
image build directory. The [earlier gate](gate.txt) on [its overlay](gate-overlay.sha256) passed 25 ARM,
10 PC and 10 RISC-V checks before adding the NixOS builder. Machine
results apply to the individual source overlays only. See [reproduction
commands](../../runbook.md#intel-installed-distribution-tests).

## Additional negative and power tests

[Failed trials](initial-failures.txt) preceded the new contracts. The
NixOS and Rocky sessions both changed packages and reached shutdown.
The VMM rejected NixOS PM1 control I/O at 0xb004 and Rocky port 0x61.
NixOS also lost a host-key file in a second abrupt-stop trial. The
dual-media runs rejected the missing driver log even after guest
ENXIO. Root now requires [driver notification](../../pci.md#poweroff-and-secondary-disk-qualification)
before reporting readiness. No earlier trial counts as a pass.

The long-checkout host tests hit the Unix socket path limit.
After moving the two socket fixtures to private short directories,
[host tests](host.txt) passed including the separately selected SATA
case. The tested [dependency snapshot](qualification.lock) pins spin
0.9.9. [ACPICA 20251212](aml.txt) evaluated four zero elements and
disassembled and recompiled the PCI DSDT without warnings. The host
test exercised every 16-bit control word and rejected byte sleep.
See [sources](aml-overlay.sha256). Reproduce with acpica-tools installed.

```sh
make test-x86-config-host test-x86-acpi-aml
```

### Independent second host disk

[Source overlay](secondary-overlay.sha256). The host generated a
separate writable 1 MiB disk containing random bytes. The guest saw
only vda. Both boots required a failed privileged write open on a
manufactured second block device node. The host compared the entire
unassigned file after each exit, separately from checking all 4 GiB
of the primary disk. The test covers device exposure through this
guest interface. It does not establish hostile-kernel containment
against arbitrary fabricated requests.

|Distribution|Elapsed|Evidence|
|---|---:|---|
|NixOS|144.348 s|[Result](nixos-secondary.json), [events](nixos-secondary.jsonl), [denials](nixos-secondary.txt)|
|Rocky Linux|264.218 s|[Result](rocky-secondary.json), [events](rocky-secondary.jsonl), [denials](rocky-secondary.txt)|

## First complete shutdown and restart sequences

The [S5 overlay](s5-overlay.sha256) ran the installed sessions with
three independent VMX launches each. Times include building the root
image. The first launch stopped abruptly at login. Launches two and
three both completed a privileged PTY session with the same pinned
server identity, a three-packet ping, disk checks, sync and VMM S5.
The identity tuples in the events give boot ID, machine ID and root
filesystem UUID in that order. The two authenticated boots must have
different boot IDs, identical machine IDs and identical root UUIDs.

|Installed system|Elapsed|Observed package change|Evidence|
|---|---:|---|---|
|Rocky 9.9|720.892 s|Verified signatures, installed which 2.21-29.el9 and upgraded to 2.21-30.el9_6. The newer version passed RPM verification after restart.|[Result](rocky-s5.json), [events](rocky-s5.jsonl), [transcript](rocky-s5.txt)|
|NixOS 26.05|526.166 s|Installed which and then added nano to a new user profile generation. The second generation and both programs survived restart.|[Result](nixos-s5.json), [events](nixos-s5.jsonl), [transcript](nixos-s5.txt)|

NixOS changed a profile in this trial. It did not upgrade an existing
package. A repeat with immediate shutdown failed after SSH disconnected
before acknowledging the poweroff command. That failure remains in
the [trial history](initial-failures.txt). Never infer poweroff from
transport closure. None of these tests demonstrates a full system
upgrade, unmodified guest migration or boot from the disk firmware.

## Package upgrades with acknowledged shutdown

Run each installed-root suite separately on the Intel host with the
inputs above and the [qualification lock](qualification.lock) as Cargo.lock.

```sh
make qualification-nixos-session
make qualification-rocky-session
```

[The shutdown change](https://github.com/jordanhubbard/agentos/commit/c8042c3927)
schedules poweroff five seconds ahead. SSH must acknowledge the timer
and the VMM must observe S5 independently on both authenticated boots.
The [earlier overlay](rocky-upgrade-overlay.sha256) differs from the
[final overlay](fuse-overlay.sha256) only in the two NixOS session
profiles. Both overlays are relative to 2827e882fa. The timer alone
passed with the earlier NixOS profile in 610.875 s
([result](nixos-timer.json), [events](nixos-timer.jsonl),
[transcript](nixos-timer.txt)).

The final NixOS profile installed FUSE 2.9.9 from the local store and
ran `nix-env -u` to upgrade to 3.17.4. The profile generation changed,
the old executable disappeared and fusermount3 reported 3.17.4 before
and after restarting. Both sessions saw a writable ext4 root on vda
and received all three ping replies. Elapsed time was 612.449 s
([result](nixos-upgrade.json), [events](nixos-upgrade.jsonl),
[transcript](nixos-upgrade.txt)).

Rocky 9.9 used the earlier overlay. It verified both RPM signatures,
upgraded which from 2.21-29.el9 to 2.21-30.el9_6 and verified the
newer package after restart. The two boot IDs differ while the machine
ID and root UUID match. Elapsed time was 769.784 s
([result](rocky-upgrade.json), [events](rocky-upgrade.jsonl),
[transcript](rocky-upgrade.txt)).

These are local package updates on installed roots. Both profiles
still supply the kernel and initrd externally. No physical disk
installation, AMD guest execution or transfer of a running x86 guest
was exercised.

[Clean regression run](regression.txt) at c8042c3927 passed all 45 board
checks. The xtask unit run reported 377 passes and one ignored test.
The running ARM endurance test uses a separate revision.
