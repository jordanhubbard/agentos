# Portable admission lab on Linux x86-64

[Issue 462](https://github.com/jordanhubbard/agentos/issues/462) ·
[Build](../../runbook.md#build-a-portable-admission-lab) ·
[Acceptance](../../acceptance.md#admission-archive-in-the-portable-cluster-lab-462) ·
[Trust boundary](../../../TCB.md#portable-disk-experiment)

The [runner](../../../../xtask/src/qualification/lab.rs) has a
build-time choice of exactly one desktop identity. A distinct target
directory prevents collision with the old executable. The new build
adds only the admission archive route to the existing lab commands.
It cannot select the EFI writer. The standalone archive contains
the earlier QEMU virt firmware and worker inputs, the reviewed
[HP and Pi archive](../admission-kit/README.md), and no live keys.
All membership principals and voters are local to the Linux harness.

## Reproduction

Use the [recorded tools](environment.txt) and [source overlay](source.sha256).
The private package is retained on the shared checkout. From its root
verify the external pin, then follow the extracted LAB.md instructions.

```sh
set -eu
kit="$PWD/_build/evidence/portable-admission-BjUI1Jww"
pin="$PWD/docs/qualification/dec21/archive-lab/archive.sha256"
(cd "$kit" && sha256sum --strict -c "$pin")
stage=$(mktemp -d /var/tmp/lab.XXXXXXXX)
tar --zstd -xf "$kit/agentos-lab.tar.zst" -C "$stage"
cd "$stage/agentos-lab"
sha256sum --strict -c SHA256SUMS
sha256sum --strict -c MEDIA.sha256
```

[Runner](SHA256SUMS) and [media](MEDIA.sha256) checks
[passed](verification.txt) outside the checkout. The [expansion](expand.json)
took 52.722 s. Both [raw disk hashes](disks.txt) matched the
[prior pins](../admission-kit/disks.sha256). SD matched the payload
with no writes and refused raspi4b. Only pc99.raw participates in the
cluster from this pair. The Arm member uses QEMU virt with empty
or managed media. The worker suites use separate dual-UART firmware.

## Controls

Build make qualification-portable-cluster-kit with the same lab inputs
and the legacy desktop present. For the [identity controls](denials.txt)
invoke each runner with the other desktop digest for cluster-nodes.
Request rehearse with BOOT_KIT_EXPORT=admission on the old binary
and BOOT_KIT_EXPORT=efi on the new one. All four commands failed.
Use AOS_PORTABLE_LAB=1 throughout. The [damaged inner archive](damaged.json)
had byte offset 1 replaced by X. No extraction or publication occurred.
The [altered desktop](changed.json) used a separate raw copy with
offset 1024 replaced by X and the correct expected digest. Staging
failed before any QEMU launch. Both guardians cleaned up.

[Host checks](checks.txt) used cargo test -p xtask --offline --features
admission-lab, make test-host policy-check and make qualification-desktop-write.
The last ran the SATA test ignored by the regular suite. No changes
were made to target code or device authority. These trials do not
establish physical boot, Pi 5 execution, host fencing or transparent
guest migration.

## Execution

The independent suites ran concurrently in separate evidence and
scratch directories on one host. Each uses independent local voters.
Times include initialization and teardown. They do not measure
downtime. These receipts identify the [same runner](SHA256SUMS).

| Scenario | Seconds | Observation |
|---|---:|---|
| [Membership](cluster-nodes.json) | 65.779 | Five boots, two restarts and clone denial |
| [Gateways](cluster-gateways.json) | 44.779 | Two of four killed, two rotations, no lost command retried |
| [Managed I/O](cluster-guest-io.json) | 92.042 | Lost create reply, busy refusal and slot release, then clean destruction and three stale denials |
| [Arm authority](arm-authority.json) | 25.706 | Two healthy starts and zero starts after majority loss |
| [Arm reconciliation](arm-reconcile.json) | 46.119 | Four stores restored, three successors and one withheld after claim |
| [Arm fencing](arm-fence.json) | 66.706 | Seven cold replacements including operator loss |
| [Arm cleanup](arm-cleanup.json) | 9.549 | Sentinel survived supervisor death and four children were reaped |

The [membership](cluster-nodes.jsonl), [gateway](cluster-gateways.jsonl)
and [I/O](cluster-guest-io.jsonl) excerpts include the same expanded
desktop SHA-256 at preparation and after restart. The two Arm virt
profiles use different firmware and disks. The managed case tests
a 512 MiB Buildroot guest. Its network requests and local disk data
do not establish uninterrupted execution.

## Cold recovery and publication denial

The [cold guest run](cluster-guest-recover.json) took 98.675 s.
The replacement's parent was the interrupted workload and it read
an inherited sector. The [supervisor loss trial](restore.json) took
114.406 s with AOS_CLUSTER_GUEST_LOSS=restore on cluster-guest-io.
It reaped seven adopted processes, retained the source digest and
completed a new guest whose parent matches the lost job. Both released
the slot. See [recovery](cluster-guest-recover.jsonl) and
[restore](restore.jsonl) event excerpts. Neither preserved guest RAM.

Repeat cluster-guest-recover with AOS_CLUSTER_GUEST_DAMAGE set to
parent-digest and parent-attachment separately as in LAB.md.
[Digest change](parent-digest.json) and [attachment replacement](parent-attachment.json)
both failed as required with changed recovery lineage and clean
guardian teardown. The [first](parent-digest.jsonl) and
[second](parent-attachment.jsonl) event excerpts show the retained
claim and published=false. Replacing the link with identical content
still changes its store revision. Both failures kept that slot reserved.
