# Quorum authorization of Arm execution

[Issue 445](https://github.com/jordanhubbard/agentos/issues/445) ·
[Criteria](../../acceptance.md#arm-execution-under-quorum) ·
[Reproduction](../../runbook.md#arm-worker-authorization-with-local-quorum)

## What is trusted

One Linux x86-64 supervisor holds the private UART and monitor.
It starts the [qualified Arm payload](../arm-port/README.md) only
after copying and hashing a regular file against the pinned digest.
Three disposable etcd 3.5.16 processes on the same host use the
[existing mTLS and role setup](../../../../xtask/src/qualification/quorum/membership.rs).
The Arm role can submit a proposal and read its own state. It cannot
publish admission or write another node's proposal. The supervisor
exercises all identities, including bootstrap root and the controller.
A compromised supervisor can bypass policy. There is no independent
remote identity inside the seL4 system.

The [controller](../../../../xtask/src/qualification/quorum/membership/worker.rs)
compares the exact proposal and slot predecessor, requires an unused
issuance key and atomically records ownership and issuance while
deleting the proposal. Tokens bind this fixed board, payload digest,
worker and epoch. The [operator](../../../../xtask/src/qualification/arm/port.rs)
consumes the grant to send a single START. A committed grant can be
lost before execution. Only the observed local STOP or fault retirement
precedes a release transaction. A timeout yields no grant. Existing
workers are not leased or automatically stopped on quorum loss.

## Results

The first trial mBC6S6 left a contending proposal eligible after
retirement. The revised transaction deletes it on retirement and
requires a new submission. A stale proposal, duplicate grant,
overlap and the old proposal after retirement all failed comparison.
The [healthy control](healthy.jsonl) launched the second worker and
observed its expected cross-write fault. In the [minority](minority.jsonl)
the harness killed and reaped two voters before the identical final
decision. Both minority runs got empty output and the terminal error
`Error: etcdserver: request timed out`. Worker counters remained frozen
and no second resume appeared. All four boards exited via QMP.

| Run | Total ms | Healthy worker 1 publications | Minority worker 1 publications |
|---|---:|---:|---:|
| fS2wt1 | 26169 | 4535 | 4900 |
| kjFEZA | 25429 | 4914 | 4753 |

Appending one byte to the private image produced the [expected refusal](negative.json)
before launching any process in the suite. Both positive runs used
[the second source overlay](second.sha256) before narrative edits.
The [trial overlay](trial.sha256) identifies the earlier experiment.
These results do not establish cross-host fencing, migration or recovery.

The final host overlay passed 350 xtask tests. The separately selected
SATA integration case, host tests and policy checks also passed.
Arm admission nCHjjL passed with all seven artifact hashes unchanged.
The quorum scenario changes the harness only.

## Supervisor loss probe

In a separate manual fault run 9LuMsw, launch the same xtask binary
directly with a fresh private TMPDIR and the same ARM_PORT_IMAGE.
Capture its PID. At the first resume marker stop that child with
SIGSTOP, inventory only its direct children, then send SIGKILL to that
supervisor. Check the exit status and all four child PIDs after one
second. The last reply reported worker one active with 34 publications
and 38 denials. [Observed process exits](supervisor-loss.txt) show
the supervisor died with status 137 and QEMU and all voters were gone.
The Linux [launcher](../../../../xtask/src/cmd_test.rs) sets the parent
death signal before exec. This observation depends on the same host
kernel. It cannot fence an unreachable machine.

SIGKILL bypassed temporary-directory cleanup. Ten test keys remained
under the isolated owner-only directory. After confirming process
exit the two generated subdirectories and empty parent were removed.
Use a fresh private directory for each run. Never reuse credentials
or resume an uncertain decision from those files.
