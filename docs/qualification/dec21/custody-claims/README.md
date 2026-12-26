# Local reservation cleanup after two process deaths

[Criteria](../../acceptance.md#custodian-loss-before-releasing-a-consumed-slot) ·
[Launch and recovery](../../custody.md#consumed-slot-after-custodian-loss) ·
[Authority](../../roles.md#release-of-an-already-consumed-activation)

The original board supervisor and then its subreaper died. A fresh
process checked the persisted inventory and released the reservation.
The same Linux host, original private etcd voters, volumes, credential
administrator and test driver survived. Each trial had its own QEMU
Buildroot workload, AArch64 boards, private switch and store. The
claims below concern local process loss after successful publication.

|Final case|Owner → activation → release revisions|Cleanup reply|Kill to verified release|
|---|---|---|---:|
|[Claimed, two slots](used2.json)|7 → 8 → 10|Received|6331 ms|
|[Claimed, three slots](used3.json)|9 → 10 → 12|Lost|6351 ms|
|[Retired, two slots](unused2.json)|7 → 8 → 10|Received|6146 ms|
|[Retired, three slots](unused3.json)|9 → 10 → 12|Lost|6365 ms|

The interval starts when killing the publisher and includes negative
tests and quorum interruption. No guest resumed. The old activation
was preserved and no running writer remained. The extra revision
between activation and release is inventory publication. The three
release audits shared one revision even after a lost reply.

Each run refused a live publisher with free volumes, changed inventory,
a different inode for either disk, a changed byte on either disk, a
source lock, a minority, stale owner, stale spare when applicable and
replay. The replacement certificate could neither delete activation
nor change the inventory or promotion audit. The former writer could
no longer change owner or delete activation. Fresh replacement requests
were denied after role revocation. These permissions still trust the
replacement to issue the intended transaction.

[Earlier claimed](claimed2.json) and [retired](retired3.json) trials
passed before moving hashing to the locked descriptors and adding
the second inode and corruption tests. The [cold control](cold.json)
verified epoch 3 recovery and 18 target records with the existing
two-slot recovering phase. Its 31.664 s interval ends at the recovery
receipt. The consumed-slot path does not provide that service.

## Reproduce

Use the [four-run matrix](../../custody.md#consumed-slot-after-custodian-loss)
in the Linux lab, plus these regression checks.

```sh
proof=docs/qualification/dec21/custody-claims
sha256sum --strict -c "$proof/fd.sha256" "$proof/../planned-check/fixtures.sha256" "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
make test-host policy-check
make qualification-desktop-write
export TMPDIR=/var/tmp
unset AOS_CUSTODY_LOSS AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
timeout -k 15 405 make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=claimed AOS_SUPERVISOR_SLOTS=3
timeout -k 15 405 make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=recovering AOS_SUPERVISOR_SLOTS=2 AOS_CUSTODY_LOSS=before
```

Versions lists the source parent and cached NVMe checkout last.
fd.sha256 identifies the final overlay. Earlier run receipts use the
substitutions in run.delta. The [check summary](checks.txt) includes
the ignored temporary disk test run separately. No generic OS gate
ran for these host experiments. Each JSON file is a filtered excerpt.
Event times from different processes have separate origins. The harness
preserves raw logs locally. Public receipts omit command lines, private
paths, credentials and packet contents. Private command logs are kept in
_build/evidence/custody-claims-4zudeF.

The [surviving-custodian control](baseline.json) also passed with
a claimed activation and three slots on the final overlay.
