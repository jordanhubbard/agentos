# agentOS disk lab for Linux x86-64

Internal development kit for a trusted local account. This runs QEMU
and local etcd processes and deliberately kills test processes. Use
private storage on a disposable host. Never write these images to
physical media. Neither a Pi nor an HP installer is included.

Use etcd and etcdctl 3.5.16, QEMU system emulators for x86-64 and
AArch64 10.2.1, openssl, uname, sha256sum, mcopy, mdel, sfdisk, sgdisk
and fsck.fat on PATH. Supply OVMF_CODE_4M.fd and OVMF_VARS_4M.fd in
/usr/share/OVMF. The host needs Landlock, seccomp, procfs, local
loopback, subreaper support, GNU tar, timeout and zstd. Allow memory
for multiple emulators and use short comma-free paths.

Check the outer archive against an independently trusted digest before
extracting. From a fresh extraction run the following in the directory
containing this file. Stop on any failure.

```sh
set -eu
sha256sum --strict -c SHA256SUMS
sha256sum --strict -c MEDIA.sha256
export TMPDIR=/var/tmp AOS_PORTABLE_LAB=1 AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
if test -f agentos-hp-pi5b-admission.tar; then
  test ! -e pc99.raw.zst || exit 1
  ADMISSION_ARCHIVE="$PWD/agentos-hp-pi5b-admission.tar" BOOT_KIT_EXPORT=admission \
    timeout -k 15 650 ./agentos-lab qualify rehearse > expansion.log
  cat expansion.log
  result=$(sed -n 's/^Qualification evidence: //p' expansion.log)
  test -n "$result" && test -d "$result/raw-disks" || exit 1
  (cd "$result/raw-disks" && sha256sum --strict -c SHA256SUMS)
  export PC99_INSTALLED="$result/raw-disks/pc99.raw"
  export PC99_INSTALLED_SHA256=3c62703491e451ea0ead1ef2dc7649593b985ff7595870ce07ea930571d00131
else
test ! -e pc99.raw && test ! -L pc99.raw || exit 1
zstd -d --sparse pc99.raw.zst -o pc99.raw
export PC99_INSTALLED="$PWD/pc99.raw"
export PC99_INSTALLED_SHA256=03704bb5fb38f25da1fc89b69dde0ed09d52220896b03f57f18f90e8473f01d6
fi
printf '%s  %s\n' "$PC99_INSTALLED_SHA256" "$PC99_INSTALLED" | sha256sum -c -
export ARMVIRT_BOOT_DIR="$PWD/empty"
timeout -k 20 660 ./agentos-lab qualify cluster-nodes
if test -f agentos-hp-pi5b-admission.tar; then
  timeout -k 20 660 ./agentos-lab qualify cluster-cold
fi
timeout -k 20 660 ./agentos-lab qualify cluster-gateways
export ARMVIRT_BOOT_DIR="$PWD/managed"
timeout -k 20 660 ./agentos-lab qualify cluster-guest-io
timeout -k 20 660 ./agentos-lab qualify cluster-guest-recover
AOS_CLUSTER_GUEST_LOSS=restore timeout -k 20 660 ./agentos-lab qualify cluster-guest-io
```

The admission variant requires 60 GB of free scratch. It contains a
reviewed inner archive and an executable pinned to that desktop alone.
Use a fresh shell without inherited disk selectors. Check the expansion
receipt for successful guardian cleanup, SD board refusal and zero SD
writes. Keep pi5b.raw separate from the QEMU virt firmware. Only the
matching desktop disk participates in the cluster runs.

Require successful cluster results under _build/evidence with no remaining
children and scratch removed. Check installed_disks for the ordinary
scenarios. The admission-only cluster-cold scenario reports installed=true,
physical=false and 18 boots. It restarts three local etcd voters and tests
launcher and operator loss while the Linux harness stays up. Keep its
reservation and serial evidence with result.json. The last test requires
seven adopted children reaped before a fresh election, retirement and
cold replacement. RAM, CPU and connection state are lost. There is
no physical host fence. These commands do not join an external cluster.

The inputs include the U-Boot 2024.07 source archive, profile
configuration and build recipes. Treat the runner and development-signed
images as trusted lab inputs only. Preserve local receipts separately
and review third-party source and licensing obligations before sharing.

The original disk lab accepts the four cluster suites above. The expanded desktop
digest is fixed in the executable. Supplying a different digest with
a replacement image fails before staging. The runner retains internal
controller, gateway, recovery and guardian commands and one Buildroot
capacity query. Run the kit only as a trusted local user. The command
restrictions do not isolate a hostile operator.

For two additional failure tests, keep the managed profile and repeat
cluster-guest-recover with AOS_CLUSTER_GUEST_DAMAGE=parent-digest and
then with AOS_CLUSTER_GUEST_DAMAGE=parent-attachment. Each must return
failure with "changed recovery lineage, slot retained" and record
parent_damage, retained and published=false in events.jsonl. Reject
timeouts, unrelated failures and incomplete cleanup. The latter test
deletes the attachment and puts back the identical value at version
one. The controller detects its changed etcd revision.

## Optional Arm worker disk

Expanded archives also have admission/port.raw and admission/port-boot.bin.
After verifying the archive, SHA256SUMS and MEDIA.sha256 as above, run
from the extraction directory. The worker suites require Linux x86-64,
the AArch64 emulator, OpenSSL and local etcd tools. They need neither
an expanded PC disk nor a source checkout. Use a short temporary path.

```sh
set -eu
unset ARM_PORT_IMAGE
export TMPDIR=/var/tmp AOS_PORTABLE_LAB=1
timeout -k 15 180 ./agentos-lab qualify arm-authority
timeout -k 15 230 ./agentos-lab qualify arm-reconcile
timeout -k 15 230 ./agentos-lab qualify arm-fence
timeout -k 15 180 ./agentos-lab qualify arm-cleanup
```

Each run prints its evidence directory. Require result.json passed.
The first three require clean guardian receipts. The last deliberately
kills the inner supervisor. Require the outer sentinel check, reaping of
all four children and removal of private scratch. Each board boots
through the matching U-Boot with a read-only virtual disk. The runner
pins the pair independently of the supplied text manifests. Never put
this disk on a Raspberry Pi. It requires QEMU virt with two UARTs.
Cold replacement discards volatile state and only fences local children.
In this build arm-fence requires seven cold replacements. The claimed
and active cases kill the delegated UART operator. Require QEMU to
remain running before the independent custodian pauses it. The crash
case also kills the first replacement and recovers again in crash/repeat.
The supervisor, operator and guardian share a trusted host account.

## Supervisor death during release

With the managed profile, run these separately after checking both manifests.

```sh
AOS_CLUSTER_GUEST_LOSS=before-release timeout -k 20 660 ./agentos-lab qualify cluster-guest-io
AOS_CLUSTER_GUEST_LOSS=after-release timeout -k 20 660 ./agentos-lab qualify cluster-guest-io
```

The ARM emulator and gateway have already exited at this point. Require
five adopted processes reaped and a new election with the same voters.
In events.jsonl, publication_reconciled must show already_committed false
and true respectively. Check the recovered disk against the original
guest digest and look for one inherited record and two new records.

Repeat with release-claim and release-pin as the loss settings. Require
failure with "conflicting release evidence, replacement refused" and
a successful conflict-held comparison. Reject any replacement guest,
timeout or incomplete cleanup.

## Supervisor death with a pending release

This case also requires /usr/bin/curl with HTTPS support. Keep the
managed disk settings above. Use only the disposable, private voters.
No other client can share their transaction counters during the run.

```sh
AOS_CLUSTER_GUEST_LOSS=pending-release timeout -k 20 660 ./agentos-lab qualify cluster-guest-io
```

Require outstanding_release with two stopped followers, started equal
to baseline plus one, handled equal to baseline and pending equal to
one. Six adopted processes must include the transaction client. The
reopened voters may report either outcome. If already_committed is
true, require the same release revision and no job-publish grant.
Otherwise require one publish-recovered success and one denial.
Require the replay denial and the cold disk checks in both cases.
