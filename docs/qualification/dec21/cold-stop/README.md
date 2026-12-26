# Stop worker loss before a durable local decision

[Criteria](../../acceptance.md#stop-worker-loss-before-durable-local-decision),
[authority model](../../custody.md#lost-cold-stop-transaction-reply)
and [setup and reader commands](../../volume.md#reconcile-after-controller-death).
The tests use QEMU ARM virt with Buildroot on one x86 Linux host.
Three local etcd processes start with mTLS. One voter is already down
at the cold stop. The two or three slots refer to emulated board capacity.
All disks and decisions use private local NVMe directories.

Apply the source overlay from verified.sha256 to the scratch checkout
base in the last line of versions.txt. The preceding line identifies the
source parent. Each trial checked the overlay. Use a new volume and
ledger per invocation. The pilot used first.sha256 before the added
start-record denial, proof parser test and minority probe.

```sh
set -eu
export TMPDIR=/var/tmp
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
unset AOS_RESTORE_LOSS AOS_RESTORE_TAKEOVER AOS_VOLUME_PIN AOS_VOLUME_FAULT AOS_COLD_LEDGER
export AOS_VOLUME_ROOT="$(mktemp -d /var/tmp/witness.XXXXXXXX)"
ledger=$(mktemp -d /var/tmp/decision.XXXXXXXX)
timeout -k 15 405 make qualification-checkpoint-supervisor AOS_CUSTODY_LOSS=witnessed AOS_CUSTODY_COLD=stop-loss AOS_SUPERVISOR_PHASE=claimed AOS_SUPERVISOR_SLOTS=2 AOS_COLD_LEDGER="$ledger"
```

Use the filename to select phase, slots and mode. For example
retired3-stop-loss uses retired, 3 and stop-loss. Fault producers must
fail. Inspect the actual reason before interpreting a refusal or kill.
Retain the failed receipt. Only mode 1 should exit successfully.

In stop-loss, require the controller to die after the decision is
synced and before opening the root. Try a normal reader with the
pending event pin only as a rejection probe. Then use the ledger
reconciliation and boot commands linked above. Repeat reconciliation
after boot and require stale rejection. For stop-before and stop-conflict
require no decision file, denial of reconciliation and a retained
pending marker. For mode 1 require the same volume receipt on a
second ledger read.

## Failure history and controls

Filenames start with the exact overlay used by the producer. Reader
checks of the pilot used final.sha256. The later runs use the same
overlay for producer and reader. [Initial](checks.txt) and
[revised](verified-checks.txt) host gates used cargo test --offline
-p xtask and make test-host policy-check qualification-desktop-write.
No target code changed. The full board gate was not rerun.

The [pilot](first-claimed2-stop-loss.jsonl) lost the worker and then
the observer. The [new boot](boot-first-claimed2-stop-loss.json)
matched all four records. In the next overlay the
[two-slot case](final-claimed2-stop-loss.jsonl) passed the same
readback, but the [three-slot case](final-retired3-stop-loss.json)
failed the timeout assertion. The [voter log](final-timeout.jsonl)
shows the read index timeout. The helper recognized only the client
deadline and did not save the exact client diagnostic. The revised
implementation records the terminal diagnostic and uses the existing
[quorum timeout parser](../../../../xtask/src/qualification/quorum/decision.rs)
for both allowed outcomes. It requires unsuccessful exit and empty
standard output. The server log alone cannot establish the exact
client error for that first failed run.

In the two-slot disposable control (final-claimed2-1), omit the ledger
and volume root. Compare with the retained mode 1 controls that
provide both. No pending record should be created in the disposable
experiment. In each fault run compare the worker PID and death event,
denied writes after permission changes, read transaction decision,
and any later receipt. Raw serial and voter logs remain in private
test directories. The excerpts here omit command lines.

## Revised results

The [claimed](verified-claimed3-stop-loss.jsonl) and
[retired](verified-retired3-stop-loss.jsonl) runs both recorded
`Error: etcdserver: request timed out` while only one member
was responsive. After the paused member resumed, both observers
read stop revision 14 for start revision 13. The two instances and
pins differ. The observer then persisted its decision and died to
SIGKILL, as required by stop-loss.

[Death before sending](verified-claimed2-stop-before.jsonl) left
the owner at the admission revision. [Wrong pin](verified-retired2-stop-conflict.jsonl)
left an empty owner and a conflicting stop record. Both returned
cold stop unconfirmed and both follow-up processes refused missing
decisions. [Clean publication](verified-retired2-1.json) and
[readback](clean-verified-retired2-1.json) agreed.
The [missing configuration](missing-ledger.json) control omitted both
directories and was refused before voter startup.

| Phase | Ledger reconciliation | New guest trial |
|---|---:|---:|
| Claimed | [143 ms](retry-verified-claimed3-stop-loss.json) | [27.260 s](boot-verified-claimed3-stop-loss.json) |
| Retired | [186 ms](retry-verified-retired3-stop-loss.json) | [27.222 s](boot-verified-retired3-stop-loss.json) |

Both new guests verified the original four-record digest and produced
generation two with the admitted parent pin. Reconciliation was then
refused as stale. All guardian receipts recorded scratch removal and
zero remaining children. Times include individual trial cleanup and
exclude the earlier quorum outage. These are cold boots on one host.
The observer must survive until local decision sync. No simultaneous
loss of voter custody, physical power loss or RAM continuity was tested.
