# Installed EFI sessions and cold disk transfer

[Session criteria](https://github.com/jordanhubbard/agentos/issues/486) and
[cold transfer criteria](https://github.com/jordanhubbard/agentos/issues/487)
extend the [earlier EFI boots](../disk-efi/README.md) on Linux with nested
Intel VMX. Use those prerequisites plus the [session setup](../../runbook.md#intel-installed-distribution-tests)
and OpenSSL. Allow at least 60 GiB free per private checkout. The guest
disks contain host keys. Keep all raw images and the full logs private.
Each command installs into new regular files. Use a separate checkout
per simultaneous build.

```sh
export TMPDIR=/var/tmp
sha256sum -c docs/qualification/dec24/efi-transfer/transfer.sha256
AOS_TEST_EFI_MOVE=1 timeout -k 20 4200 make qualification-rocky-efi-session
AOS_TEST_EFI_MOVE=1 timeout -k 20 4200 make qualification-nixos-efi-session
```

Without the environment variable the restart reuses the same disk.
For either distribution the initial login probe ends by stopping QEMU.
Rocky recovers its SSH host key from a private copy of the root partition
with journal replay. NixOS provisions its host key before disk creation.
The lab trusts the builder and local operator. The probes use disposable
client keys and a pinned host key over an isolated forwarded SSH port.
The next two instances must acknowledge systemd shutdown and the VMM
must independently report S5. Only the second of the three guests upgrades
a package. There is no kernel, bootloader or system generation upgrade.

## What is transferred

Only after the upgrade, identity checks, sync, S5 and QEMU exit may the
controller rename the launch file, remove write bits, sync it and record
its SHA-256. The [disk copy](../../../../xtask/src/qualification/disk_move.rs)
uses the [cold volume TLS channel](../../../../xtask/src/qualification/handoff/checkpoint/volume/move_lab.rs).
Both ends use fresh pinned certificates on loopback. The receiver chooses
its own path and knows the exact size and digest independently of the stream.
The receiver must refuse a missing client certificate. A sender stopping
at 1 MiB and a flipped final byte in a full staged disk must each leave
the receiver directory empty. A successful retry requires a fresh file,
sync, full readback, exclusive publication and directory sync. The restart
launch uses only that new inode. After poweroff the controller checks
the original launch path remains absent and hashes the retired copy again.

A single trusted Linux supervisor performs both sides. The path and mode
checks serialize its own operations. An independent privileged writer can
bypass them. No cross-host fence, quorum handoff or power-failure guarantee
follows. On error retain the private evidence tree, inspect the last
completed step and start over with a new fixture. Never relaunch both
copies. No RAM, vCPU state or active TCP connection crosses this boundary.
The reported transfer interval includes handshake, clean disk copy,
sync, readback and publication. It excludes the test failures, source
retirement and both guest boots. It cannot measure live migration downtime.

## Firmware writes

[Initial results](early.jsonl) rejected an unexpected partition change
after login. The original requirement to preserve all FAT bytes was
incorrect. Five observed first boots created the same 9846-byte NvVars
file with SHA-256
`1f4cc3664fb997a040ece03f903f22e852187f5c4050851bc7175dc59badbfe6`.
The two distributions' fresh fixtures retained byte-identical GRUB
applications. Diagnostic reboots changed the order of variables and
left bytes beyond the final logical file length. A no-build diagnostic
was refused by the VMX harness, so subsequent 40-second snapshots used
fresh builds. Those intentional deadline stops supplied disk samples only.

The [verifier](../../../../xtask/src/qualification/disk_efi.rs) now
requires the original MBR, exact size, identical bytes outside the known
firmware writes, and pinned post-write contents for FSInfo fields, both
FAT chains, directory records and all 20 NvVars clusters. The only
variable field is a range-checked FAT write time. The stage selects
first-boot or reboot contents. This is a narrow fixture check. Changed
firmware or a different FAT layout requires new evidence. A separate
scratch test replayed captured first, second and third boot partitions
and rejected individual mutations in the boot area, both allocation
tables, directory, timestamp, payload, variables, slack and final byte.
The hashes do not establish Secure Boot or attestation.

## Timing diagnostics

[Early failures](early.txt) include the initial one-sided TLS close
and the [child-spawn timing issue](https://github.com/jordanhubbard/agentos/issues/488).
The last visible peer 041 does not identify the missed sample.
In a disposable build only, delay the untraced generation 2 sample
before the check and resample the elapsed time.

```c
if (generation == 2 && !trace) {
    while (ticks() - start < hz) {}
    elapsed = ticks() - start;
}
```

The failure diagnostic printed 62500853 ticks at 62.5 MHz and the
test stopped. Removing that injection and running
`make test-child-spawn QEMU_TEST_TIMEOUT=300` passed with the original
one-second guest deadline. The natural failure remains unexplained.

## Results

Both transfer runs used [these sources](transfer.sha256) over
cfb2838170 on one Linux host with nested Intel VMX. The host tests
also include [the timing diagnostic](host.sha256). The diagnostic
changes only the ARM child-spawn test.

|Guest|Received bytes|Verified transfer|Including injected failures and retirement|Whole suite|
|---|---:|---:|---:|---:|
|[Rocky 9.9](rocky.json) · [events](rocky.jsonl) · [SSH output](rocky.txt)|8,724,152,320|10.621 s|25.134 s|724.000 s|
|[NixOS 26.05](nixos.json) · [events](nixos.jsonl) · [SSH output](nixos.txt)|8,725,200,896|10.060 s|24.961 s|760.869 s|

Rocky 4eeo4u verified RPM signatures, upgraded which from 2.21-29.el9
to 2.21-30.el9_6 and verified it again after transfer. NixOS ICRdmP
replaced FUSE 2.9.9 with 3.17.4 and checked the new package profile
generation on restart. Both used the received disk with a new boot ID,
unchanged machine and root identities, and three gateway replies before
and after. The retired digest remained unchanged. Both guardians
reported scratch removal with no remaining children.

The early records include two runs per distribution rejecting all
firmware writes and one per distribution comparing just the logical
NvVars file. The latter check missed nonzero bytes in cluster slack
and failed. The complete chain pin covers those bytes too.
The transfer component test originally saw a reset from a one-sided
TLS close. The sender now waits for the receiver's close notification.
The repeated component test also refused publication over an existing file.

The [regression summary](regression.txt) covers 389 main xtask passes
with one ignored, host tests, policy checks and the repeated gate
with 25 ARM, 10 generic PC and 10 RISC-V board passes.
[Standalone samples](peer488.txt) peaked at 0.406048 ms without tracing
and 0.445344 ms with tracing. In the [full gate](gate488.txt) the
untraced peak was 0.364032 ms. Traced generation 26 reached 61976654
ticks or 991.626464 ms. This near miss and the earlier failure preclude
a general latency guarantee.
