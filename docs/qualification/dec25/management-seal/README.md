# Bind SSH management boot bytes through QEMU startup

[Issue 514](https://github.com/jordanhubbard/agentos/issues/514) ·
[Criteria](criteria.txt) · [Earlier one-use enrollment](../management-replay/README.md)

## Failure and controlled reproduction

On 88937ab4 the Linux launcher read Linux and initrd, compared them to
the enrollment, durably unlinked that record and then passed filenames
to QEMU. A later write to either file could change what QEMU loaded.

The [test](../../../../xtask/tests/management.rs) provisions two
diskless service VMs successively on one loopback port with different
host pins and disposable administrator keys. The first admitted root
session removes its authorized key. A new login must fail. Retrying
that enrollment must fail even after removing stale sockets.

During replacement the test uses PTRACE_TRACEME only on its own child.
It waits for the launcher and then QEMU exec traps. At the second it
checks the launcher consumed enrollment, then overwrites the new initrd
in place with the retired one before QEMU reads it. The test detaches,
boots actual QEMU/KVM and attempts SSH. This needs Linux child tracing
permission. No production process tracing, host device path, external
network or persistent credential is involved.

With the new test on the original launcher, the revoked key and old
host pin produced UID 0 ([before](before.log), expected exit 101).
This required local access to rewrite the image. No unprivileged tenant
access to those files is assumed. The [first fix](corrected.log.gz)
passed. The final version also keeps the inherited descriptors above
stdio and exercises both oversize refusals.

## Fix and boundary

The [launcher](../../../../xtask/src/bin/agentos-management.rs) copies
each boot input into a separate private Linux memfd. It applies write,
grow, shrink and seal locks before hashing the copy. It then verifies
the existing manifest and role and consumes enrollment as before.
QEMU reads those sealed bytes via /proc/self/fd/N. Merely keeping a
descriptor to the source would still allow an in-place edit. See
[Linux file seals](https://man7.org/linux/man-pages/man2/F_ADD_SEALS.2const.html).

A 128 MiB per-file ceiling bounds additional RAM during
admission. The launcher checks size before copying and limits actual
reads to one byte beyond the ceiling to detect growth. The dedicated
service host needs memfd sealing, procfs and room for both copies.
The boot files contain secrets. Keep QEMU, the host, the builder,
the operator and the output directory trusted. This does not protect
against restoring an enrollment, replacing the manifest, running
QEMU directly, controlling an existing root shell or compromising
the service host. The independent fencing lab uses another launcher.
No seL4 proof or physical console claim follows.

## Reproduce

Use [the management setup](../../dec21/management/README.md) with the
pinned MGMT_DEPS, MGMT_ARM and MGMT_WRITER. The original failure can
be tested in a disposable checkout of 88937ab4 by copying only this
revision's xtask/tests/management.rs and running the first command.
Use a new output path on every full run.

```sh
timeout -k 10 140 taskset -c 16-19 cargo test --offline --locked -p xtask --test management management_reenrollment -- --ignored --nocapture
work=$(mktemp -d /var/tmp/aos-seal.XXXXXXXX)
export MGMT_RESULT="$work/results"
timeout -k 15 720 taskset -c 0-15 make qualification-management
taskset -c 20-23 cargo test --offline --locked -p xtask
taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
```

The unfiltered suite checks readback after overwrite and unlink,
seal flags, refusal of writes and resizing, malformed inputs and
the eight-process race on a failed exec. The separate qualification
run uses actual administrative SSH sessions and disposable target
files. Keep any VM outputs in a private directory. After an uncertain
launch follow the recovery procedure in the management setup.

## Final results

[Four roles and substitution](roles.log.gz) passed in 123.75 seconds.
Each role verified a UID 0 session, denied a wrong administrator key,
wrong host pin and reverse forwarding, and denied fresh login after
revocation and reuse of the enrollment. [Disk hashes](result.json)
matched and the harness removed its scratch directory.

|Role|Elapsed ms|Observed target|
|---|---:|---|
|[Arm installer](arm-installer.json)|52201|Pi 5 disk readback on AAVMF|
|[Arm runtime](arm-runtime.json)|8616|Arm virt [worker admission commands](node.jsonl)|
|[x86 installer](installer.json)|31625|PC99 disk readback on OVMF|
|[x86 runtime](runtime.json)|14558|Cold boot diagnostics through root task parking|

The management VMs were x86 KVM. The separate targets ran under TCG.
Arm runtime used the pinned admission image, not the Pi disk. The PC99
runtime used the newly written test disk. No physical disk persistence
or HP console was tested. The dedicated Linux VM grants administrative
access to its own tools and explicit target channels.

[Versions](versions.txt) and [source IDs](source.txt) identify the run.
The [host suite](final-host.log.gz) and [xtask tests](final-xtask.log.gz)
passed with 572 tests passed and 15 ignored in the latter. Both ignored
management tests ran separately above. The full OS gate was not repeated
for this Linux launcher change.
