# AArch64 v7 source scan experiment

See the [commands and metric definitions](../../receiver.md#direct-sweep-timing)
and [acceptance criteria](../../acceptance.md#overlap-source-hashing-with-direct-pre-copy).
Each trial uses two independent seL4 boots on the same Linux host,
Buildroot, one migrating 512 MiB guest, separate storage replicas,
a trusted relay and local quorum. Use TMPDIR=/var/tmp and wrap
each transfer with `timeout -k 15 530`. Run no physical disk commands.

[Versions](versions.txt) starts with the repository parent and the
local build cache base. To reconstruct code inputs, start at the
parent and use these overlays from the change containing this report.
The checksums cover the overlay on the older cache base. They are
not hashes of the entire build environment.

| Group | Files from this change | Overlay |
| --- | --- | --- |
| baseline | none | [prior](../installer/inputs.sha256) |
| candidate | checkpoint/precopy.rs | [workers](pipeline.sha256) |
| bounded | above plus checkpoint.rs | [workers and token window](inputs.sha256) |
| final checker, host tests, QMP-only and storage mismatch | above plus receiver_series.rs | [checker override](checker.sha256) |

All paths are under xtask/src/qualification, with both checkpoint
files under handoff. Trials within a group ran serially. Groups,
the separate soak and other tests overlapped. This sample cannot
establish a worst case or isolate CPU contention. Compare runs use
an additional full QMP dump and are excluded from timing series.

Each directory contains reduced controller receipts and event streams.
They retain workload and cut identities, timings, digests, execution,
fencing and cleanup checks. Raw console logs and packet samples remain
on the lab host. Use the final checker with each group separately.
It distinguishes unlabelled traces from two-buffer sweeps. It cannot
distinguish token search implementations by trace alone. Use the input
manifests for that distinction. The mixed baseline and candidate replay
failed with `mixed RAM hash profiles` as required.

In [guards.jsonl](guards.jsonl) unprefixed damage, limit and compare
use candidate, while b- entries use bounded. A damage or mismatch
receipt must have passed=false. Inspect the error and absence of
commit and dispatch. A successful limit scenario means cancellation
and preserved source execution. The storage case uses the compare
command with AOS_FP_SOURCE_RAM=file and AOS_FP_STORAGE=mismatch.

The cap checks require source resumption before storage revocation,
no final fp-cut, and a terminal cancelled-storage-revoked event.
The source writer is deliberately revoked at test cleanup. Requiring
the entire trace to lack a revocation would incorrectly fail both
cancellation tests. For storage mismatch require the recorded owner
to remain staged-1 after failed activation. This leaves the source
stopped and does not demonstrate automatic recovery.
