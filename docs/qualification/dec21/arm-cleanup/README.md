# Cleanup after an Arm supervisor crash

[Issue 446](https://github.com/jordanhubbard/agentos/issues/446) ·
[Criteria](../../acceptance.md#arm-authority-cleanup) ·
[Runbook](../../runbook.md#linux-arm-authority-cleanup)

The [manual probe](../arm-authority/README.md#supervisor-loss-probe)
showed that parent death signals alone left temporary private keys.
Arm authorization now runs under the existing Linux
[guardian](../../../../xtask/src/qualification/cleanup.rs). A separate
subreaper retains the private scratch directory identity, reaps adopted
children and removes that directory only after draining its descendants.

The [fault injection](../../../../xtask/src/qualification/cleanup/exercise.rs)
requires observed worker progress over the management UART. It pins the
supervisor, guardian, voters and QEMU through pidfds, locates the key
and UART socket, then sends SIGKILL to the supervisor. The comparison
of reaped and observed PIDs must be exact. A late cut after eviction
fails. An unrelated process and a sibling file must both survive.

The nested failure record is intentional. Keep it with the outer
receipt. This lab exercises loss of one process while the Linux host
and guardian survive. Simultaneous host loss, durable key erasure,
remote fencing and automatic restart remain outside this test.

[Five consecutive trials](trials.jsonl) passed on madmax. Each observed
cleanup after 40 ms with the 20 ms polling interval. All four pinned
children were reaped, no child remained and the sentinel checks passed.
The [ordinary run](ordinary.json) passed both healthy and minority
scenarios with clean exit and scratch removal. The [source overlay](guarded.sha256)
precedes these narrative edits. Host tests, policy checks, default
xtask tests and the separately enabled SATA test passed.
The [existing cleanup suite](regression.json) passed all four fault cases.
