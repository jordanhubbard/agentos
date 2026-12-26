# Recovery publication with installed disks

[Acceptance](../../acceptance.md#managed-disk-release-after-recovery) ·
[Reproduction](../../runbook.md#recovery-publication-under-concurrent-metadata-changes) ·
[Guest controller](../../../../xtask/src/qualification/quorum/membership/gateway/guest.rs)

The Linux supervisor used to check the parent when consuming the
permit and then publish the child's disk without checking the parent
again. A concurrent writer could invalidate the link and leave an
apparently valid successor. High impact for recovery integrity within
this lab. The lab controller is privileged and the guest lacks store
credentials.

The controller now obtains the first-write revision of the release
through a linearizable read. The issue transaction compares the parent
release and disk at that revision and creates the attachment together
with the child issuance. Consumption and publication compare both
pairs, their values and the parent job identity. Publication also
compares the child claim revision, checks cancellation and quarantine,
and releases the slot atomically with the new disk. A second attempt
must fail. Comparing values and key versions alone misses deletion and
recreation. This protects the observed revisions through the transaction.
It cannot detect wholesale forgery before observation or fence an
administrator. Controller loss before recording the original revisions
outside the process remains a separate recovery boundary.

## Reproduction and receipts

The first line of [versions](versions.txt) is the source parent.
The second is the local NVMe build base with [overlay](final.sha256).
Use the pinned disk lab inputs from the [previous build](../disk-runner/README.md).
Run the commands below, then the installed tests in the runbook.
The lab instructions were updated before packaging.

```sh
cargo test --offline -p xtask
make test-host policy-check qualification-desktop-write
make qualification-portable-kit
```

[Host checks](checks.txt) include an explicit run of the ignored SATA
test. The private archive under _build/evidence/portable-qlsTt3 passed
[outer](archive.sha256) and [extracted](verify.txt) checks. The separate
runner used the existing expanded PC99 raw with the required digest
and its own extracted managed ARM profile. No physical writes.

Each JSON result includes the run directory name. Matching JSONL files
contain selected events. The .in file records the final publication
comparison and operation. The trusted x86 Linux host ran three local
etcd voters and QEMU PC99 and ARM virt boards. Each run verified all
64 MiB of the one-record parent and three-record successor. Times
include startup, fault injection, verification and teardown. These are
cold boots with new RAM, clocks and connections. No guest migration,
hardware fencing or Pi 5 boot is inferred.

| Scenario | Total ms | Outcome |
|---|---:|---|
| [Lost gateway reply](normal.json) | 104944 | Released once |
| [Supervisor killed](restore.json) | 118301 | Seven adopted processes reaped, cold restart and release |
| [Digest overwritten](parent-digest.json) | 96699 | Expected failure, slot retained |
| [Attachment recreated](parent-attachment.json) | 96119 | Expected failure, slot retained |
| [Extracted runner](portable.json) | 96826 | Lost gateway reply, released once |

All five guardians removed scratch with zero remaining children.
The negative runs used the same publication operation as success.
[Digest](parent-digest.jsonl) and [attachment](parent-attachment.jsonl)
traces show a second transaction confirming retention before teardown.

Append one blank line to each .in excerpt to restore etcdctl framing.
