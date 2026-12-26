# Cold Arm replacement after UART loss

[Issue 448](https://github.com/jordanhubbard/agentos/issues/448) ·
[Criteria](../../acceptance.md#cold-arm-replacement-after-transport-loss) ·
[Runbook](../../runbook.md#arm-cold-replacement-after-uart-loss)

## Authority and recovery

The [grant recovery lab](../arm-reconcile/README.md) stops when a
dispatch claim survives an ambiguous reply. This separate experiment
keeps the supervisor and its original child handle alive. It uses
the pinned QEMU virt board and the same disposable mTLS cluster.
One Linux x86-64 host runs three etcd voters and two successive
single-core Cortex-A57 TCG machines. Both boots use the same seL4
Microkit debug image and 2 GiB of emulated RAM.

    Worker grant → bound QEMU child → ambiguous execution
        → block admission → wait for child exit → publish exit
        → new board and proposal → grant → IPC progress → retirement

The [operator](../../../../xtask/src/qualification/arm/port.rs)
checks serial outcomes independently. It never sends another
management command on the interrupted stream. Seven bytes sent
does not prove how many bytes reached the controller. Reading a
single reply byte tests an incomplete response at the client.

| Case | Interruption | Required source trace |
|---|---|---|
| partial | Last START byte withheld | No resume |
| start | Consume only the START reply version | Resume without eviction |
| stop | Consume only the STOP reply version after load | Resume and eviction |
| crash | Kill active QEMU after at least 4096 publications | Resume without eviction |

[Source](../../../../xtask/src/qualification/quorum/membership/worker.rs)
retains the process handle, slot and original grant. All voters restart
from disk. The old dispatch remains consumed, and an Arm client trying
to write the exit marker must get permission denied. For disconnects
the supervisor pauses the board through QMP, refuses to publish exit
for a live child and demonstrates a failed takeover transaction before
quitting and waiting. For the forced crash, even the killed board's
reservation blocks takeover until the supervisor waits and records exit.

The controller compares the prior owner and dispatch claim before
writing a single exit record and invalidating any pending proposal.
The crash trial drops the exit transaction reply unread and requires
a new comparison against the durable record. The successor carries a
different boot identity even though worker ID and local epoch restart.
It must reject an old proposal, stale exit transaction and duplicate
dispatch. A cold start loses all volatile work. Only this trusted
supervisor can bind the record to a real wait. The host could bypass
policy. The record provides no physical fencing, disk exclusivity,
distributed lease, guest migration or supervisor crash recovery.

## Observations

[Three complete runs](runs.jsonl) exercised all four cases. Each
record links the PID bound to the original grant to the paused or
unpublished PID and the waited PID. All twelve runs observed denial
before wait, and wait before replacement launch. The replacement
started at zero counters and stopped with stable counts. The guardian
reported no remaining descendants and scratch removal in all three
outer runs. The table links the corresponding first-run event extracts.

| Case | Min to progress (µs) | Max to progress (µs) | Min publications at observation |
|---|---:|---:|---:|
| [partial](partial.jsonl) | 1383800 | 1839169 | 4428 |
| [start](start.jsonl) | 1476942 | 2525415 | 4326 |
| [stop](stop.jsonl) | 1487947 | 2585039 | 4227 |
| [crash](crash.jsonl) | 1777774 | 2302548 | 4570 |

The host timer starts immediately after closing the interrupted socket
or just before triggering the process kill. It ends at the first
sample showing increasing replacement progress of at least 4096.
It includes local voter recovery, waiting, boot, authorization and
the work itself. It excludes fault detection and the final STOP.
This measurement cannot predict physical recovery time.

[Initial source](first.sha256) covers the three UART cuts. Runs
ku3FfG and O5fqC2 passed those checks. The ordinary admission suite
V8L4LQ reproduced all seven prior image hashes. The [expanded source](crash.sha256)
adds the crash case. Both manifests precede these narrative updates.

On the expanded source the Arm authorization, reconciliation and
supervisor cleanup regressions passed. The default xtask run passed
351 tests. The separately selected SATA test, host tests and policy
checks passed. This is a host harness change. No kernel, firmware
or guest image change is required.
