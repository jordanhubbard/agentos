# Quarantine before remote ownership transfer

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Prior fault](../parallel-volume/#fault-boundary) ·
[Checks](checks.txt) · [Run identifiers](instances.txt) · [Trust boundary](../../../TCB.md#remote-resources-during-arm-migration)

A corrupted paused receiver previously failed locally after the separate
resource quorum had granted both services to Beta. Both withdrawals
still start on source storage revocation. New live trials keep both
services sealed until the controller records a receiver decision.

## Decision and enforcement

1. The [local controller](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
   checks the imported state, paused disk through two paths, blocked
   QEMU write and isolated NIC. It creates the validated marker once in
   the private directory shared with the host resource controller.
2. After both seals, the [validator](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
   compares the resource instance, prior owner and start, successor
   intent, storage and network proofs, service port and absence of
   both a previous decision and a destination start in one etcd
   transaction. Its mTLS role can write only validation/2. A worker
   exit or timeout before the marker selects quarantine. An uncertain
   transaction result stops the controller. Missing approval cannot
   authorize a new writer.
3. In the live lab, the [arbiter and destination worker](../../../../tools/management/owner.c)
   require the first version of a ready decision for that instance,
   epoch and port. [Storage and publication](../../../../tools/management/custody.c)
   independently require the same decision before opening epoch two.
   They still require owner and start records and consume separate
   single-use grants. Neither a local marker nor an elapsed timeout
   grants a service by itself.

The validator is a trusted process on the test host. Its credential
is separate from the controller VM, arbiter and workers. It has the
technical ability to replace or delete its key. The protocol trusts
the validator and root administrator to preserve it. The marker is a
private per-run signal and has no network authority. No hardware or
formal assurance follows from this arrangement.

## Fault results

Each fault used seven KVM management VMs, two QEMU Cortex-A57 boards
with a 512 MiB Buildroot guest and two separate local etcd clusters.
The resource lab had already lost the original controller, its
successor and a voter leader. We flipped the last byte of the private
64 MiB destination disk after import. The early NBD digest differed
from the frozen image in both orders. The guest worker failed as
required, before a local commit, grant, dispatch intent or dispatch.
The outer tests passed after verifying the quarantine.

|Fault and first withdrawal|Recorded owner|Active resource epoch|Guest dispatch|
|---|---|---|---|
|[Corrupt disk, storage](storage/events.jsonl)|Alpha|None|Refused|
|[Corrupt disk, network](network/events.jsonl)|Alpha|None|Refused|
|[Before ownership, storage](before/events.jsonl)|Alpha|None|Withheld|
|[After ownership, network](during/events.jsonl)|Beta|None|Withheld|
|[After both grants, storage](after/events.jsonl)|Beta|Beta|Withheld|

In both corruption runs the arbiter refused a second ownership request.
After killing that VM the host attempted to replace quarantine with
ready. The compare failed. We revoked the validator role, checked
that a stale credential could no longer write, then read the durable
decision from the surviving quorum with a linearizable read. The owner
remained Alpha. Its old grant could not be reopened. No start or grant
for Beta existed. Neither name in the owner key alone nor the death
of a process proves a fence.

The retained Alpha client kept submitting requests. Both services
refused more old and new requests during the probes. The storage and
publication sequence counters remained fixed at 490 and 490 in the
storage-first trial and 488 and 487 in the network-first trial.
Each trial blocked ten stale guest writes. Neither trial admitted
Beta guest I/O. A fresh public connection returned EOF. The volume
hash after shutdown matched the source at revocation. The [storage](storage/guest/result.json)
and [network](network/guest/result.json) worker errors retain the
precise refusal. The outer and guest guardians reported zero remaining
children. A preliminary storage-first trial also passed before the
final replay checks were added.

## Recovery boundary

For a quarantined instance keep both services sealed. Inspect
validation/2, owner, start/2, grant/storage/2 and grant/network/2
using linearizable reads. Preserve the frozen volume and digest.
Never clear the seals, delete the decision or reuse an old epoch to
force a restart. Recovery requires a separately verified replacement
and fresh admission. This lab tests quarantine. It does not implement
automatic repair, restoration of a destroyed quorum or recovery from
loss of the shared test host. The after-grants case still has a remote
owner without guest dispatch. Later failures after a valid decision
remain a separate recovery boundary.

## Reproduction

Use the [lab dependencies](../live-budget/#reproduce) and the same
CPU topology. Start with no other AOS overrides.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
unset AOS_FENCE_FIRST AOS_RESOURCE_INTERRUPT
cargo xtask fetch-guest --profile buildroot.toml
timeout -k 30 2160 taskset -c 0-15 make qualification-live-quarantine
for fault in before during after
do
    first=storage
    if test "$fault" = during
    then
        first=network
    fi
    AOS_FENCE_FIRST="$first" AOS_RESOURCE_INTERRUPT="$fault" \
        timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence
done
cargo test --locked --offline -p xtask --test live_fence
```

The archived fault records retain phase events, selected role and
refusal evidence, provider logs and guardian results. Command lines
and credentials are omitted. The [offline test](../../../../xtask/tests/live_fence.rs)
also rejects modified decisions, active epochs, counter movement,
changed final hashes and prohibited local transitions. It trusts
local records and cannot detect coordinated forgery.

## Healthy controls and timing

All three [transfers](series.json) passed functional replay including
receiver approval, ownership, atomic readback and resumed guest I/O.
No backwards guest clock sample was observed. Every callback missed the
strict five-second limit. Both the live [campaign](campaign.json) and
offline check returned 2. These observations on a shared host do not
isolate the cost of the new transaction.

|First withdrawal|Callback (µs)|Final stop to dispatch upper bound (µs)|Transfer (µs)|
|---|---:|---:|---:|
|Storage|6426782|3238736|29917776|
|Network|6271615|3034751|27626073|
|Storage|6680398|2813728|29494428|

Run the fresh series with the same exports above.

```sh
timeout -k 20 3400 taskset -c 0-15 make qualification-live-fence-series
```

To replay the archived pairs from the repository root in a fresh shell
without AOS overrides, check both the failure reason and the exact report.

```sh
set -e
o=docs/qualification/dec26/quarantine
out=$(mktemp -d)
tar -xzf "$o/receipts.tar.gz" -C "$out"
p="$out/proof"
rc=0
FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" \
    make GUEST_OS=none qualification-check-live-fence >"$out/replay.log" 2>&1 || rc=$?
test "$rc" = 2
grep '^{"all_callbacks' "$out/replay.log" | cmp - "$o/series.json"
grep '^Error: application deadline missed' "$out/replay.log"
```
