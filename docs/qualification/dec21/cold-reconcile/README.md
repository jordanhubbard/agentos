# Reconciliation after controller death

[Criteria](../../acceptance.md#reconcile-a-witnessed-cold-publication)
and [reproduction and assumptions](../../volume.md#reconcile-after-controller-death).
Use the [witnessed volume environment](../witness-volume/README.md)
on a single Linux x86 host with QEMU ARM virt boards, Buildroot, three
local etcd voters, separate owner-private directories on local NVMe
and no physical devices. Each scenario has a fresh volume and ledger.
The last two entries in versions.txt identify the parent and scratch
checkout base. Source overlays were verified before execution.
[Host checks](checks.txt) used cargo test --offline -p xtask and
make test-host policy-check qualification-desktop-write. This changed
the host harness. No full board release gate was repeated.

Set phase and slots from the filename, e.g. claimed2 means claimed and
two slots. Use the suffix for AOS_CUSTODY_COLD. Producer and reader
failures are preserved as failed results. A crash requires SIGKILL and
complete guardian cleanup. Selected records in jsonl files exclude
command lines and credentials. A manifest pin in the event stream is
only for negative probes. No trusted decision files are published here.

The [pilot](first-claimed2-crash.json) used first.sha256 before adding
the second SIGKILL injection and component tests. Its reader used
final.sha256. All final cases used final.sha256 for both sides.

## Procedure

1. After the crash producer exits, try the ordinary volume reader without
   the ledger using the pending pin from the last event. Require refusal.
2. For claimed2, before admission probe a new empty ledger, then one
   containing only an empty JSON object in stop.json. Try an independent
   copy of the still pending volume with the original ledger. In the
   original test volume change byte 10485760 in gen-1/disk.raw to X.
   Require refusal before removing the marker. Restore the saved original
   and verify its complete SHA-256. Move the marker aside, create an empty
   0700 directory in its place and require refusal. Restore the original
   marker. Run reconciliation twice.
3. For retired3, add AOS_VOLUME_FAULT=after-admit only to the first
   reconciliation. This kills the observer after directory sync and
   before any receipt. Repeat without the fault.
4. Compare each retry's instance, pin and stop revision against the
   original publication and stop events. Use only the successful retry
   receipt for a new guest. Compare the generation two parent pin and
   records_sha256 against the first generation and cold-readback event.
   Run reconciliation again after boot to check stale refusal.
5. For claimed3-pending, verify that no stop.json was produced and the
   marker survives reconciliation refusal. For retired2-1 compare a
   clean producer's receipt to a fresh reconciliation read.

## Results

The [pre-stop controller](final-claimed3-pending.jsonl) preserved ownership.
[Reconciliation](prestop.json) found no decision and left the gate closed.
The [clean case](normal.json) returned the original receipt without
opening a second time. Missing-file and malformed-record results include
the underlying I/O or JSON cause. The initial evidence collection expected
only the outer error and stopped at the missing file. The complete errors
were checked and retained, and the negative probes finished.

[Claimed](final-claimed2-crash.jsonl) and [retired](final-retired3-crash.jsonl)
both lost the controller to SIGKILL. The ordinary reader was denied
in each. The [claimed retry](retry-final-claimed2-crash.json) returned
the same pin as the [initial admission](open-final-claimed2-crash.json).
In the retired case the [second kill](kill-final-retired3-crash.jsonl)
followed the admission sync at revision 14. Its
[retry](retry-final-retired3-crash.json) took 153 ms including cleanup.
The [fresh boot](boot-final-retired3-crash.json) completed in 26.439 s.
These are single measurements on the local host. No recovery interval
for a physical cluster is implied.

The [other boot](boot-final-claimed2-crash.json) took 27.827 s. Both
recovered the producer's record digest and wrote generation two with
the exact original parent pin. Both rejected the old decision after
that advance. All guardian receipts recorded zero children left and
scratch removal.
