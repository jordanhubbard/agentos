# Independent guardian loss

Before extending cleanup, require a live Buildroot guest and private
etcd voters, pinned process identities and a guardian SIGKILL. With
the original launcher still present, require that all children die
and are reaped before removing only the pinned scratch directory.
Check that unrelated state and a sibling process survive. Preserve
serial, events, failure and cleanup receipts. Never grant workload
release. Reject path substitution. Retain the early, worker and
launcher process group failure cases and their 25 s limit.

## Process and directory identity

Run `timeout -k 20 540 make qualification-cleanup` in a private
Linux checkout with the cluster prerequisites in [the runbook](runbook.md).
Each protected xtask launcher runs one lab with no unrelated children.
It registers as a child subreaper before launching the existing guardian.
Each supervisor holds a descriptor for the same initially empty private
directory. The guardian opens the launcher's descriptor through procfs
and verifies its identity and permissions before starting work.
Both rely on trusted host processes, procfs and exclusive local scratch.
An attacker with the controller's UID is outside this boundary.

On guardian signal death, the launcher waits for the guardian, drains
its own adopted children to ECHILD and checks the pinned device and
inode before removal. Pending receipt names include the publisher PID
so an interrupted guardian cannot block the launcher's failure report.
No recovery code reads PIDs or paths from an old receipt to select
a signal or deletion target. No supervisor connects to the store.

## Loss of both supervisors

On simultaneous loss or reboot, retain evidence and quarantine remaining
scratch. Preserve any persistent logs and pending receipts separately.
Treat test credentials as exposed. Stop automatic admission and establish
external writer fencing and durable ownership before recovery. Directory
names, saved PIDs and guest timeouts cannot establish these facts. There
is no authenticated persistent cleanup authority across reboot. The
procedure deliberately leaves unverified data in place. Reboot and
storage durability under abrupt power loss remain untested.

## Evidence on Linux 7.0.0-48-generic

With a3fb46ac40 plus [these inputs](dec20/guardian-loss.sha256),
Rust 1.98.0, QEMU 10.2.1 and etcd 3.5.16,
[WX0Tcr](dec20/cleanup-WX0Tcr.json) passed four injections.
Observation took 60 ms for early launcher death, 60 ms for worker
death, 40 ms for launcher group death after login and 40 ms for
guardian SIGKILL after login. In cluster-ceagB7 the launcher reaped
five children. The worker, two voters, the user network QEMU and
the ARM board were gone. The unrelated process and file survived.
The inner trials failed as required. Selected inner receipts, events
and serial output are under `_build/evidence/guardian-loss-1220`.
An earlier build passed F0aAJJ before the additional path check.

`cargo test -p xtask` passed 226 unit and two integration tests including
directory replacement and symlink refusal. `make test-host policy-check`
returned zero with optional remoteos-sdl missing. The board gate was
not repeated for these host process changes.

[4Jh3ZS](dec20/recovery-4Jh3ZS.json) repeated
`qualification-checkpoint-disk-recovery` under the new supervisors.
All four records survived and service returned in 34.086 s, including
the quorum outage. The guardian reported zero remaining children.
