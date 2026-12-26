# Witnessing an unpublished reservation before process loss

[Acceptance criteria](../../acceptance.md#custodian-loss-with-a-live-board-and-no-publisher-inventory) ·
[Execution and recovery](../../custody.md#witness-before-custodian-publication) ·
[Authority](../../roles.md#independent-observation-of-a-stopped-process-tree)

Each trial ran a Buildroot workload on AArch64 QEMU virt boards with a
private switch and three local mTLS voters. After the first prepared
receiver was lost, the final receiver was paused with a claimed or
retired activation slot. The stopped custodian had no published
inventory. The outer Linux subreaper observed the live tree, matched
the disk descriptors and held the digest of the observation. Only the
custodian received the direct kill. The subreaper verified SIGKILL
status for the stopped supervisor, remaining board and switch.

|Final case|Owner → activation → release revisions|Release reply|Kill to verified release|
|---|---|---|---:|
|[Claimed, two slots](claimed2.json)|7 → 8 → 10|Received|6689 ms|
|[Claimed, three slots](claimed3.json)|9 → 10 → 12|Lost|6777 ms|
|[Retired, two slots](retired2.json)|7 → 8 → 10|Received|6670 ms|
|[Retired, three slots](retired3.json)|9 → 10 → 12|Lost|6764 ms|

All four late trials required the replacement to refuse release after
the tree died and before the witness key existed. The observer then
published the verified digest, and its grant was revoked. The original
inventory key stayed absent. The other authority mode could not use
the digest. Mutated inventory, changed data and substituted inodes on
either disk, lock conflict, minority, stale owner or spare and replay
were refused. The cut and activation matched the worker events. The
test checked takeover, release and activation audits at one revision.
Zero writers remained. Timings include negative controls. They measure
reservation cleanup. Service remained down.

The earlier [claimed](used2.json) and [retired](unused3.json) runs
published the witness key before custodian death and required refusal
of a live publisher. They cannot establish unanchored refusal after
death. The [original publication control](ordinary.json) used the
custodian's own inventory. No trial exercises independent physical
hosts, an arbitrary crash without a stopped-process observation,
an untrusted local kernel or loss of the observer.

## Reproduction

Prepare the Linux lab and run the [four-case matrix](../../custody.md#witness-before-custodian-publication).
To repeat the host checks and the ordinary publication control, use

```sh
proof=docs/qualification/dec21/custody-witness
sha256sum --strict -c "$proof/late.sha256" "$proof/../planned-check/fixtures.sha256" "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
make test-host policy-check
make qualification-desktop-write
TMPDIR=/var/tmp timeout -k 15 405 make qualification-checkpoint-supervisor AOS_CUSTODY_LOSS=consumed AOS_SUPERVISOR_PHASE=retired AOS_SUPERVISOR_SLOTS=3
```

The last two lines of versions.txt identify the parent and cached NVMe
checkout. late.sha256 lists the overlay with run.delta substitutions
for earlier receipts. The [host results](checks.txt) include the
separate temporary disk test. No generic OS gate was rerun for this
host-only change. Event groups from different processes have different
time origins. The selected excerpts omit credentials, launch paths
and unrelated events. Private command logs remain under
_build/evidence/custody-witness-RGMSdP.

The [final ordinary publication control](control.json) passed using a
retired activation and three slots. It also rejected a request framed
as witnessed custody.
