# Retiring management SSH enrollment

[Issue 513](https://github.com/jordanhubbard/agentos/issues/513) ·
[Criteria](criteria.txt) · [Operator instructions](../../dec21/management/README.md)

## Failure

An administrator removed the authorized key in a diskless Linux VM.
A new SSH session using the key failed. After stopping the VM and
removing the stale diagnostic socket, the same launcher and image
accepted the same key as UID 0. The [negative control](before.log)
reproduced this on ece3bfd2 with the new reenrollment test. The
original initrd contained the authorized key.

## Admission and recovery

The [builder](../../../../tools/management/Makefile) emits a private
enrollment file only after creating the initrd. It records SHA-256
digests for the Linux kernel, initrd, host public key, role and
authorized key file. It stays outside the VM. The dedicated
[launcher](../../../../xtask/src/bin/agentos-management.rs) checks
the exact file list, ownership, permissions, single-link regular
files, and expected role. Only arm-runtime enables the command port.
A successful unlink followed by directory sync is required before
executing QEMU. A simultaneous loser, a restarted launcher or an
uncertain launch cannot reuse this authorization. The independent
fencing lab uses a separate launch path.

After a failed launch check for a surviving service VM before starting
another. Stop it and quarantine any target with uncertain state. Revoke
the old credentials, prepare a fresh directory and approved key, run
make management-image and repin the newly generated host public key
over the trusted channel. Never recreate the enrollment file manually.

The service host and operator remain trusted. Local hashes do not
authenticate the builder. Direct boot, restoring old files, concurrent
host changes to inputs or copying a directory before launch bypass
this protection. Shells already admitted can modify the running VM.
Stopping it is still required. No tenant gets this shell. No physical
deployment, firmware changes or seL4 assurance claim are involved.

## Reproduction

Use the [pinned dependencies and firmware](../../dec21/management/README.md)
and the local QEMU installation writer, with both admission inputs
verified against boards/qemu-aarch64/admission.sha256. Use a Linux
host with KVM. Set MGMT_WRITER, MGMT_ARM and MGMT_DEPS as in that
procedure. Keep output private. No block device path is accepted.
The four-role harness requires a new results directory each time.

```sh
cargo test --offline -p xtask --test management
work=$(mktemp -d /var/tmp/aos-ssh-run.XXXXXXXX)
export MGMT_RESULT="$work/results"
make qualification-management
cat "$MGMT_RESULT/result.json"
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
```

For the pre-fix control, use ece3bfd2 with just the new
xtask/tests/management.rs. Supply MGMT_DEPS. Run the following only
on disposable credentials in the private loopback harness. The expected
failure specifically requires a successful second SSH login as root.

```sh
timeout -k 10 140 cargo test --offline -p xtask --test management management_reenrollment -- --ignored --nocapture
```

[Component checks](admission.log.gz) exercise changed inputs, missing
enrollment, a symlink, an invalid role and eight competing launcher
processes with QEMU intentionally absent from PATH. Exactly one may
reach exec and even that failure must retire the enrollment. This is
a process test. The separate KVM runs exercise actual SSH.

The [first run](full.log.gz) verified four stages and fresh credentials.
The harness then added a replay attempt after every role with both stale
socket names removed, the process race and clearer error reporting.
[Initial](full-source.gz) and [final](final-source.gz) manifests list
verified source blob IDs for the private build copy. For the initial
version apply initial.patch.gz to the final code. The host build copy
has independent Git metadata.

## Final results

Both [integration tests](final.log.gz) passed in 135.51 s on the
[recorded toolchain](versions.txt). All four roles admitted UID 0
with a pinned host and approved key, refused the wrong key, wrong
host pin and reverse forwarding, denied a fresh connection after
revocation and rejected relaunch after socket cleanup. A new runtime
enrollment with a different administrator key succeeded and rejected
the prior key. No enrolled images or private keys are included.

|Role|Elapsed ms|Observed target|
|---|---:|---|
|[Arm installer](final/arm-installer.json)|59897|Pi 5B EFI writer and readback on a disposable file|
|[Arm runtime](final/arm-runtime.json)|9002|Separate virt board, [worker control](final/node.jsonl) and sequence denial|
|[x86 installer](final/installer.json)|33730|PC99 EFI writer and readback on a disposable file|
|[x86 runtime](final/runtime.json)|14740|Cold boot of the installed PC99 disk and root diagnostics|

[Whole disk hashes](final/result.json) matched and scratch was
removed. [Console and service logs](final/diagnostics.tar.gz) cover
this local topology only. Neither the Pi firmware nor the HP USB
console was tested. [Host tests](host-final.log.gz) passed and the
[ordinary Rust suite](xtask.log.gz) passed 546 tests with 15 ignored.
Both management tests marked ignored there ran explicitly above.
No OS release gate was run for this management environment change.
