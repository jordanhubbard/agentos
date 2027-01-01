# Resource closure after a management partition

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Trust model](../../../TCB.md#remote-resources-during-arm-migration) ·
[Versions](versions.txt)

## Decision and limits

In the [previous lab](../missing-grants/) an inconclusive response
to either closure stopped the supervisor after it attempted both
commands. The [recovery path](../../../../xtask/src/qualification/quorum/remote/resources/live/closure.rs)
starts the two authenticated commands concurrently. Each has its own
VM and reverse tunnels. Thread creation failure falls back to successive
attempts. If either result is uncertain, a read-only etcd transaction
compares owner, start and the validation decision for this instance,
port and epoch, and reads both grants at one revision.

The supervisor checks the role, instance, key history and lease
absence, then queries both services over pinned SSH. Only a live
grant paired with active epoch two and an unconfirmed first attempt
permits one further conditional closure. A retired or cancelled
record paired with inactive service needs no retry. A second
snapshot must preserve terminal records and show a later revision
for each newly closed grant. The services independently serialize
the transitions and perform their own conditional writes. The lab
then deliberately repeats closure to check duplicate refusal.

A lost SSH reply alone never proves withdrawal. A disconnected
service can still exercise previously granted authority. On any
disagreement or persistent loss of contact keep the guest stopped,
withhold release and follow the [operator procedure](../grant-retirement/#operator-response).
These tests require a surviving trusted supervisor, intact quorum,
eventually reachable services and exclusive control of their data
paths. They cover neither supervisor restart nor physical fencing.

## Trials

One shared Linux host ran seven management VMs under KVM, two
Cortex-A57 virt-10.2 boards under TCG and a 512 MiB Buildroot
workload. Each trial withheld release after both grants and killed
the dedicated arbiter VM. In partition trials QMP disabled only the
first withdrawn resource's management NIC. Its data path stayed up.
The other VM closed successfully. The first transaction at revision
15 found the isolated grant live and the reachable grant retired.
After restoring the management link, status reported epochs two and
zero respectively. The supervisor closed only the former. Revision
16 contained two retired grants.

Times below are differences between supervisor events in ms, from
the management link down record to each observation. The second
snapshot precedes duplicate and data path probes. These are single
observations, with no timing guarantee or migration downtime claim.

|Run|Reachable peer closure acknowledgment|Link restored|Both grants retired in snapshot|Old guest writes refused|
|---|---:|---:|---:|---:|
|[Serial, storage isolated](serial/storage/events.jsonl)|10235.352|10300.006|10946.259|33|
|[Serial, network isolated](serial/network/events.jsonl)|192.208|10297.965|10925.903|33|
|[Concurrent, storage isolated](storage/events.jsonl)|197.231|10072.212|10691.659|34|
|[Concurrent, network isolated](network/events.jsonl)|197.494|10086.700|10697.036|33|

With storage isolated, the serial supervisor waited for the storage
SSH timeout before requesting network closure. Concurrent requests
removed that dependency. The management writer still had access
to storage while network publication was closed. In the concurrent
storage trial the final management sequence counters were 510 for
storage and 476 for network. These counters concern a separate
management workload. Neither service accepted any destination guest
operation. The checked guest volume starts after the first 4 MiB.
The digest check does not imply that the management prefix was frozen.

The [serial](serial/silent/events.jsonl) and [concurrent](silent/events.jsonl)
lost-reply trials used a temporary [SSH client change](silent.patch.gz)
to suppress both successful closure replies. Both snapshots showed
two retired records at revision 16. Each service reported inactive,
so recovery skipped both retries. Each trial refused 13 old guest
writes. The controller executable stayed the same within each group.
Only the lost-reply trials changed the management input manifest.

## Reproduce

Use the [lab prerequisites](../grant-retirement/#reproduce) in a
disposable checkout. Use the pinned management dependencies, SDK,
Buildroot assets, NBD tools and etcd clients. No physical links,
shared networks or installation media are involved.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
cargo xtask fetch-guest --profile buildroot.toml
for first in storage network
do
  AOS_RESOURCE_INTERRUPT=partition AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
export AOS_RESOURCE_INTERRUPT=retire AOS_FENCE_FIRST=storage
timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
patch=docs/qualification/dec26/closure-partition/silent.patch.gz
gzip -dc "$patch" | git apply -
timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
gzip -dc "$patch" | git apply -R -
```

The [serial baseline patch](serial/experiment.patch.gz) applies to
this revision with git apply after decompression. Use a separate
checkout and repeat the partition and silent trials there. The
[serial build](serial/versions.txt) predates the snapshot fixture
test. Archives contain selected events, quorum responses and
command output. Administrative launch commands are omitted.

## Regression evidence

The [reachable-services control](ordinary/events.jsonl) acknowledged
both initial closures without reconciliation. The guest remained
stopped by design. All seven outer tests passed and all seven nested
guest runs aborted with remote release interrupted. Both layers
reported zero remaining children and scratch removed. In every case
the owner and start records retained epoch two, both grants ended
retired, repeat closure failed, both client epochs were refused, the
publication probe saw EOF and the final guest disk digest matched the
frozen source.

The [initial compilation](first.log.gz) failed on overlapping mutable
borrows. Destructuring the pair fixed it before acquisition. The
[eleven replay tests](replay.log.gz) ran with cargo test --locked
--offline -p xtask --test live_fence. They exercise both reply orders,
missing and duplicate records, changed service state and revisions,
arbitrary release and guest dispatch. The [full regression](all.log.gz)
passed 629 tests with 33 ignored using cargo test --locked --offline
-p xtask. It includes raw etcd response checks against the six
snapshot trials with mutations of success, role keys, versions and
revisions. [Host checks](host.log.gz) ran with make test-host and the
[pinned SDL client](../cm5-join/remoteos-sdl.digest). Formatting and
[policy](policy.log.gz) passed. No new OS gate, successful migration
timing or physical isolation result is claimed.

Trailing whitespace was removed from SSH timeout diagnostics and the
silent trial error excerpts. Empty command output logs are intentional.
