# Retiring the receiver validator

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Trust boundary](../../../TCB.md#remote-resources-during-arm-migration) ·
[Earlier quarantine](../../dec26/quarantine/)

The original live protocol left a successful validator able to replace
its decision. In etcd a delete followed by a put resets the key version
to one. The same bytes and version can therefore describe a new key.

## Protocol

The [host controller](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
requires the matching owner, start, intent and both resource seals in
the initial transaction. It retains the cluster ID and revision from
that transaction. A quarantine trial also submits a conflicting ready
transaction while the validator still has access and requires refusal.

Before signaling the arbiter, the host revokes the validator role and
attempts both a put and a delete using the stale credential. Only an
explicit permission denial counts. A linearizable read by the root
operator must show the same cluster, key and value, first version, no
lease and both creation and modification at the original revision.
Later unrelated quorum updates are allowed. The validation event is
emitted only after those checks. The extra round trips are inside the
ordinary application timing window.

If the transaction reply, revocation or readback is uncertain, keep
the resources sealed. Inspect the original transaction, live role
bindings, resource records and guest state with an independent operator.
Do not retry the write or synthesize approval from the current value.
The host, root operator and validator until retirement remain trusted.
Service-side checks still rely on the ready value and first version.
The supervisor enforces the extra sequencing in this experiment.
This does not address root compromise or physical fencing.

## Reproduction

Use the [live dependencies](../../dec26/live-budget/#reproduce) and
the same CPU topology. Start without other AOS overrides. Each command
uses its own build directory. Allow the preceding trial to finish first.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
export AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
cargo xtask fetch-guest --profile buildroot.toml
for first in storage network
do
  AOS_FENCE_FIRST="$first" AOS_RESOURCE_INTERRUPT=volume \
    timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

## Observations

All runs used one host. Each QEMU run used seven management VMs,
two AArch64 TCG boards and a 512 MiB Buildroot workload. See
[versions](versions.txt) and the individual live-runner hashes.
The storage fault predates the replay marker for successful transfers.
The network fault predates the additional real quorum test and the
matched series policy check. Both use the same retirement checks.
The event extracts omit command, launch and completed step records.
These are trusted local logs. They are not signed service statements.

The [separate three-voter test](recreate.log.gz) used live mTLS roles
and the original validator permission. The validator deleted an existing
quarantine key and wrote back identical bytes. Both versions were one.
Creation moved from revision 2 to 4. The controller accepted the original,
rejected the replacement and observed deletion denied after revocation.

| Damaged receiver | Commit and read revision | Storage and network sequence after retries | Outcome |
|---|---|---|---|
| [Storage first](storage/events.jsonl) | 10 | 483 | No active service |
| [Network first](network/events.jsonl) | 10 | 489 | No active service |

Both guests failed at the expected destination NBD digest comparison.
After the second seal an attempt to record ready failed. Stale put
and delete operations failed. The arbiter refused the ownership retry.
After killing it the surviving quorum returned the quarantine value.
Alpha remained the recorded owner with neither service open. No Beta
start or grant existed. Repeated withdrawal and activation requests
were refused. Both outer tests passed. Both guest and controller
guardians reported no children remaining and removed scratch.

The [fault replay](fixtures.log.gz) checks both new archives and the
earlier ordering. Negative cases remove the delete denial and backdate
the observed revision. The [unit checks](unit.log.gz) also cover
incorrect clusters, values, revisions, leases and malformed receipts.

```sh
AOS_RESOURCE_FENCE=live taskset -c 16-27 cargo test -p xtask --locked --lib recreated_validation_is_not_the_original -- --ignored --nocapture
cargo test -p xtask --locked --lib retirement_pins_original_validation
cargo test -p xtask --locked --offline --test live_fence
```

## Healthy receiver and regression checks

The [ordinary transfer](ordinary/transfer.json) passed the guest checks.
The [resource trial](ordinary/result.json) failed the five-second
application deadline and Make exited 2. Application receipt took
5.949281 s, final stop through dispatch was bounded above by 3.486089 s
and total transfer took 26.880836 s. There were 19,078 guest clock
samples with no backward step and a largest gap of 1.826462320 s.
The [resource transcript](ordinary/events.jsonl) shows the stale
operations denied before ownership committed. The original revision
was 10. The destination and final resource disk digests matched after
revocation. Both guardians cleaned up. This single sample cannot
establish the cost of retirement or qualify migration timing.

The [reserved guest event file](ordinary/guest/reserved.jsonl.gz)
preserves the full 262144 bytes including padding. The plain JSONL
extracts are for the targeted tests. The [previous three-pair replay](legacy.log.gz)
using the [candidate archive](../live-source35/candidate/) returned
the identical report and retained its deadline failure. Follow the
[replay instructions](../live-source35/#reproduction) with mode candidate.

The [full suite](checked.log.gz) ran with cargo test --locked --offline
-p xtask and passed 664 tests with 61 ignored. The real recreation
test above ran separately. The [host suite](host.log.gz) ran on CPUs
16–27 with make test-host and the [SDL operator](../../dec26/cm5-join/remoteos-sdl.digest)
during the network fault. [Policy](policy.log.gz) and cargo fmt -p xtask
-- --check passed. These changes affect host qualification only.
