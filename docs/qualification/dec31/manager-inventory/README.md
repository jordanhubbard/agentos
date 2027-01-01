# Offline discovery after losing the submission IDs

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Acceptance criteria](criteria.txt) · [Parent](base) ·
[Reader](../../../../xtask/src/bin/place/journal.rs) ·
[Installed scenario](../../../../xtask/tests/management/history.rs)

## Operator use

Use the optional [operator journal](../manager-history/) before dispatch.
If the shell or log holding both identifiers is lost, quiesce journal
writers and use the original absolute path as MGMT_JOURNAL. No inventory,
manager credentials, request ID or boot ID is needed. Keep output private.

```sh
unset MGMT_POOL MGMT_MANAGER MGMT_REQUEST
make -s GUEST_OS=none management-journal-list
```

Require exit zero and a complete JSON array. Entries are sorted by request
ID, independent of execution order. Each intent names its job, request and
manager boot. A historical result carries the validated typed receipt.
Unconfirmed means there is an intent without a completion. This includes
refusals and possibly successful work whose receipt was lost. Follow the
[reconciliation runbook](../../runbook.md) and never resubmit on this basis.

One directory descriptor pins the private Linux directory via procfs.
The reader checks at most 4096 distinct request IDs and two 2048-byte
records per ID. An unexpected name (including a leftover temporary file),
orphan completion, nonprivate file, invalid intent or damaged completion
fails the whole scan before printing. This assumes trusted ancestors,
operator, storage and a quiescent journal. It cannot detect deleted
requests, rollback, owner forgery or prove current target state. A partial
write to the output stream can still truncate JSON. Use the exit status.

## Reproduction

Use the [installed pair dependencies and environment](../manager-history/#reproduction),
including PC99_ADMIT_DISK. Run on Linux with KVM and private scratch.
Only disposable QEMU disks and loopback SSH are involved.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
unset AOS_PC99_DISPLAY
out=$(mktemp -d)
make GUEST_OS=none test-management-place
MGMT_RESULT="$out/recovery" timeout -k 15 800 taskset -c 0-7 make GUEST_OS=none qualification-management-history
export MGMT_JOURNAL="$out/recovery/journal"
unset MGMT_POOL MGMT_MANAGER MGMT_REQUEST
make -s GUEST_OS=none management-journal-list >"$out/list.json"
jq -S . "$out/list.json" >"$out/sorted"
jq -S . "$out/recovery/inventory.json" | cmp - "$out/sorted"
make GUEST_OS=none qualification-management-pc-replay
taskset -c 16-23 make -j4 test-host BUILD_TMP_DIR="$out/host"
```

## Results

[Live test](live.gz) passed in 110.93 seconds with the [recorded versions](versions).
The harness sent the operator's receipt output to /dev/full, checked duplicate
refusal, retrieved live witnesses separately, and killed both managers with
SIGKILL. After scratch removal the list process had no pool, boot or request
variable. The harness retained IDs independently for comparison. The
[Make output](list.json) matched the [four rows](recovery/inventory.json)
after sorting JSON keys. The PC receipt reports 32 calls. Arm progressed
from 107 to 4530 with counters 5125, 0, 5128, 0 on retirement. The
second submission per architecture was refused and remained unconfirmed.

The [first corruption replay](check.gz) failed its diagnostic assertion.
The swapped receipt was rejected earlier in typed decoding than expected.
The [corrected replay](check2.gz) checks that error, exit 1 and empty
stdout. The [final replay](final.gz) covers 13 pairs including this
installation. On all three journaled pairs it rejects orphan completions,
symlinks, swapped receipts and damaged digests with no stdout. It compares
the new inventory byte for byte. The [unit suite](unit.gz) passed nine
tests. [Management](management.gz) passed 12 with seven ignored. The
live scenario was run separately. Changes after live launch were confined
to tests and evidence. No target OS changes, physical media writes,
physical boot, durability or cluster failover claims.

[Final host regression](host.gz) passed including 709 focused tests with
191 ignored.
