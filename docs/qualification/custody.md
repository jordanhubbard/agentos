# Recovering a local reservation when its custodian dies
For the scoped certificate variant, see [workload authority](roles.md#qemu-recovery-with-a-dedicated-certificate).

A QMP supervisor can fail during migration. The [first crash suite](supervisor.md)
keeps a Linux subreaper alive to adopt and reap QEMU, retain the authoritative
disk and arrange a cold boot. The [replacement experiment](../../xtask/src/qualification/quorum/supervisor/linux/takeover.rs)
kills that subreaper as well. It uses the same Buildroot writer and a
separate process to own the three local etcd members and private directory.

## Run the matrix

Use the [Linux setup](supervisor.md#repeat-the-experiment). Run sequentially
in a private checkout. Keep the printed evidence directory private.

```sh
export TMPDIR=/var/tmp
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
export AOS_SUPERVISOR_PHASE=recovering
make qualification-checkpoint-supervisor AOS_SUPERVISOR_SLOTS=2 AOS_CUSTODY_LOSS=before
make qualification-checkpoint-supervisor AOS_SUPERVISOR_SLOTS=2 AOS_CUSTODY_LOSS=admitted
make qualification-checkpoint-supervisor AOS_SUPERVISOR_SLOTS=2 AOS_CUSTODY_LOSS=finished
make qualification-checkpoint-supervisor AOS_SUPERVISOR_SLOTS=3 AOS_CUSTODY_LOSS=before
make qualification-checkpoint-supervisor AOS_SUPERVISOR_SLOTS=3 AOS_CUSTODY_LOSS=admitted
make qualification-checkpoint-supervisor AOS_SUPERVISOR_SLOTS=3 AOS_CUSTODY_LOSS=finished
unset AOS_CUSTODY_LOSS
make qualification-checkpoint-supervisor AOS_SUPERVISOR_SLOTS=2
unset AOS_SUPERVISOR_PHASE
```

The last command with two slots is the control. The three-slot cases
also kill the reconciler after its fence transaction has committed.

| Loss point | Owner when killed | Replacement action |
|---|---|---|
| before | fenced-2 | Validate the post-crash volume, admit epoch 3 and boot |
| admitted | recovered-3 | Use the existing admission for one boot |
| finished | recovered-3 | Check the stopped board's final write and release without rebooting |

## Decision path

```text
Linux lab process ── private directory lifetime and etcd member processes
  ├─ original subreaper ── QMP supervisor ── switch and seL4 boards
  │     └─ reaping evidence + disk and boot identity → inventory file
  │          └─ inventory digest + ownership conditions → quorum
  └─ fresh process ← private file + quorum readback
        └─ exclusive locks → single takeover transaction → boot or release
```

The lab waits for an explicit stop, checks the original subreaper has
no remaining children and rejects takeover while it is alive. Only after
observing its SIGKILL exit does the lab allow positive recovery. The
new process receives the instance and private lab configuration. It
reads the inventory itself. It checks a bounded snapshot against the
digest published on quorum, then decodes those same bytes.

The original subreaper attests to the supervisor and emulator deaths.
The replacement checks PID absence, private switch unreachability,
boot file digests, disk identity and exclusive locks, the source token
and the acknowledged record prefix. At finished it also checks both
cold process IDs, the second switch and the full recovered disk digest.
The original process independently reconstructed that disk before it
published the inventory. Files stay in private scratch throughout.

A conditional transaction checks the inventory digest, prior fence audit,
destination digest, owner value and revision, and the presence and exact
generation of a spare reservation when applicable. Two slots require an
absent spare. The transaction creates a single takeover record. Repeat
it before acting to verify that it fails even with unchanged ownership.
Check a second replay after release. A successful run requires both
capacity keys absent and audit records identifying the winner and release.

## Failure handling and limits

Keep the reservation charged when the inventory is missing, a process
might still be running, a media check fails, or quorum is lost. Never
clear an uncertain takeover key to force a boot. This harness can resume
only from the three published stops. A second replacement after a lost
takeover reply, crash during guest execution, or loss of the private
directory requires further fencing and reconciliation.

The same Linux UID, PID namespace, etcd credentials, file system,
emulator binaries and lab process remain trusted. Advisory locks
depend on cooperating writers. A privileged operator can bypass this
protocol. The journal and directory are synced. The final matrix uses a
private directory under /var/tmp on ext4. It tests process death only.
No part of this evidence establishes cross-host storage exclusion,
power-loss durability, seL4 kernel verification or uninterrupted service.

Measure the original supervisor kill to the new guest's durable write
and gateway response separately from the custodian kill to a replacement
receipt. Both include test activity. In finished the guest has already
responded when the custodian dies. Event times in each process use
independent origins. Use the explicit monotonic durations and the
transaction sequence when comparing processes.

## Consumed slot after custodian loss

Use the private Linux setup above and run sequentially per checkout.

```sh
export TMPDIR=/var/tmp
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
for phase in claimed retired; do
  for slots in 2 3; do
    timeout -k 15 405 make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE="$phase" AOS_SUPERVISOR_SLOTS="$slots" AOS_CUSTODY_LOSS=consumed || exit 1
  done
done
```

This mode extends the [activation trials](supervisor.md#consumed-activation-slots).
After the source, supervisor, paused destination and switch have died,
the subreaper syncs both volumes and a bounded inventory of their
identities, hashes, process IDs, activation disposition and revisions.
The publication transaction checks the cut, owner, slot and activation.
It records the inventory digest while leaving the reservation charged.
The publisher drops both locks, then stops. Even free disks must not
permit a replacement while that process lives.

The test retains a private three-member mTLS store, local directory
and credential authority. It revokes the original writer role before
granting the replacement role and kills the original custodian.
The replacement validates the digest against the store, requires the
publisher and supervised processes to be gone, checks the switch and
holds both disk locks. It hashes the open files by descriptor. The
release transaction checks the inventory, activation, source fence,
owner and optional spare. It binds the inventory and replacement PID
to the release via the takeover audit. All three audit writes share
one revision. A missing reply requires readback and replay refusal.

Keep the reservation fenced on an incomplete inventory, media mismatch,
lost quorum or uncertain process custody. Preserve the private evidence
directory and voting store. Do not recreate a volume by name, delete a
claim or infer a launch permission. Release here ends local placement
accounting. Cold recovery uses a different authority path. See the
[results and fault matrix](dec21/custody-claims/README.md).

## Witness before custodian publication

Use a fresh shell in the [Linux lab](supervisor.md#repeat-the-experiment).
Keep the local volumes and private voting store separate for each run.
Run sequentially in a prepared checkout.

```sh
export TMPDIR=/var/tmp
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
for phase in claimed retired; do
  for slots in 2 3; do
    timeout -k 15 405 make qualification-checkpoint-supervisor AOS_CUSTODY_LOSS=witnessed AOS_SUPERVISOR_PHASE="$phase" AOS_SUPERVISOR_SLOTS="$slots" || exit 1
  done
done
```

The custodian stops before inspecting the supervisor or publishing
inventory. A Linux subreaper independently checks parentage, executable
and stopped supervisor state, enumerates both QEMU children, matches
the board to its open disk and checks that the target is locked while
the source is available. It hashes the disks through the open file
descriptors and syncs a bounded inventory. It retains the digest from
the original serialization and verifies the saved bytes against it.

After removing the old writer role, the test kills the custodian.
Parent-death signals kill the stopped supervisor, target and switch.
Require a separate SIGKILL wait status for each recorded process.
The first replacement must fail with no authenticated inventory.
Only then can the observer publish its digest under a separate key.
The observation must still match the committed owner, source cut,
activation and any spare revision. The original publication key must
be absent. A replacement configured for the other authority must fail.

The [published custody checks](#consumed-slot-after-custodian-loss)
for media, process absence, release and audit still apply. The
transaction additionally checks the selected digest and single key
version, plus absence of the alternate publication. If the observer
loses the original digest or cannot account for a descendant, keep
the capacity fenced. Do not regenerate the evidence from surviving
paths or restart the guest. See the [receipts](dec21/custody-witness/README.md).

### Cold service after a witnessed release

The original witnessed experiment ends with zero writers and no owner.
The optional [cold path](../../xtask/src/qualification/quorum/supervisor/linux/takeover/consumed/cold.rs)
is for the specific frozen Buildroot disk after a stopped receiver,
custodian loss and verified death of the old tree. It cannot restore
arbitrary media or resolve a missing observation. The outer observer
retains a hash of the boot manifest while the custodian is still alive.

```text
stopped target   -> witness inspects tree, pins volumes and boot manifest
custodian killed -> reap supervisor, switch and target
release worker   -> compare witness, owner, slot and activation, retire owner
observer         -> revoke release worker, reacquire both disk locks
cold principal   -> empty owner and spare slot + exact release and activation
                 -> recovered-3 + one-time cold-start audit in one transaction
replacement      -> verify boot bytes, copy frozen disk, start new guest
                 -> read records, write test sector, sync, ping, fresh HTTP
observer         -> confirm board exit, compare both originals and copy
cold principal   -> delete owner + create cold-stop at matching admission
observer         -> revoke cold role and verify denial
```

The spare slot is already free. No transition reuses the activation
token or writes a new value to it. The new admission checks its
revision and value, the source fence, the witness digest, three common
release revisions and absent start and stop records. The start value
includes the disk and boot hashes and previous release revision.
Refuse an older release, retry of admission, stale stop or a new start
after stop. The probe separately verifies the boot file hashes at use.
It reads all records from guest disk and checks a whole-volume digest
against an independently constructed expected image. By default recovery
writes are discarded after verification. With a dedicated AOS_VOLUME_ROOT,
the [durable variant](volume.md#retain-a-witnessed-cold-disk) reserves a
locked root before cold admission, binds generation one to cold-stop,
and admits readers after revocation and full revalidation.

For failures after admission, preserve the reservation. Inspect the
original quorum, owner, activation, witness, takeover and both cold
audit records. Confirm process and storage exclusion independently.
Never clear the reservation based on elapsed time. This local test
has no automated recovery from a second loss during cold service.
A wrong manifest after admission must leave the owner held with no
cold board and no cold-stop receipt. Quorum outage or failed revocation
requires operator review. The lab destroys its temporary voters at
teardown, so these results establish no durable physical fence.

See [commands and results](dec21/witness-cold/README.md).

### Lost cold publication receipt

With the [independent local ledger](volume.md#reconcile-after-controller-death),
a second observer can complete publication after the original controller
dies following verified stop and revocation. The ledger becomes trusted
for this action. Reconciliation is read-only with respect to the guest
image. It opens the local admission gate and returns the original pin
without executing a guest. A separate boot consumes that generation.
Failure before the decision is recorded still requires operator review.

### Lost cold stop transaction reply

The Linux lab can delegate the conditional stop after guest exit to a
[one-shot worker](../../xtask/src/qualification/quorum/supervisor/linux/takeover/consumed/stop.rs).
The observer retains the disk locks, verified manifest pin, admission
revision, exact start record and voter processes. The worker receives
a copy of the temporary cold client identity. Before delegation, the
observer replaces write access to the start record with read access
and probes the denial. The worker can still write the owner and stop
keys. It is trusted to use the conditional operation. Local processes
share a UID and the file layout is no sandbox against a hostile worker.

The worker sends the stop transaction with the reply directed to
/dev/null, then stops. The observer checks for descendants, kills and
reaps the worker, revokes the role, probes denial and reads a single
linearizable transaction using its monitor identity. It requires
absent owner and spare keys, the original start value at its original
revision, and a single permanent stop record binding the start revision
and expected first generation pin. The returned stop revision must lie
after admission and within the read snapshot. This check also runs for
ordinary cold releases. The observer rechecks the original activation
before persisting a decision.

The cleanup guardian has no store access. The observer and voters
must survive until the [separate local decision](volume.md#reconcile-after-controller-death)
is durable. A pre-send death leaves ownership reserved. A stop with
a different pin can leave ownership empty but cannot authorize this
disk. Never infer permission to boot from an empty owner alone.
