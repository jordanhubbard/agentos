# Lost grant replies during live migration

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Acceptance criteria](criteria.txt) · [Acquisition versions](versions.txt) ·
[Trust assumptions](../../../TCB.md#remote-resources-during-arm-migration)

## Release and recovery

Previously the first failed grant read returned before both services
could be asked to close. The [host controller](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
now checks both completed cutover commands. Only a successful exit
and exactly prepared, sealed and granted on separate lines count as
an acknowledgment. The controller consumes the SSH children before
reopening voter tunnels. A send error, timeout, refusal, malformed
output or incomplete pair withholds guest release. The supervisor
attempts both closures and never retries a grant to discover its outcome.
A service can retire a consumed grant or cancel an unused slot.

This concerns the paired resource grant step after owner and start.
Earlier SSH failures, disappearance of the supervisor, unavailable
services and failure during closure need independent reconciliation.
If either closure or readback is inconclusive, keep the workload
quarantined. Follow the [operator procedure](../grant-retirement/#operator-response).
A surviving quorum owner or start record alone cannot authorize restart.
There is no automatic replacement here.

## Four single-host QEMU trials

Seven KVM management VMs coordinated a 512 MiB Buildroot workload on
two 2 GiB single-vCPU AArch64 virt-10.2 boards using Cortex-A57 TCG.
The [client](../../../../tools/management/custody.c) skipped its final
line only after the service applied a real grant. SSH exited successfully.
In the two selected fault runs the supervisor killed the dedicated
arbiter VM before retirement. Both service VMs and a quorum remained
reachable. No physical host or shared network was interrupted.

|First withdrawal|Omitted reply|Arbiter loss injected|Missing reply event to second closure reply|Outer result|
|---|---|---|---:|---|
|[Storage](storage/events.jsonl)|Storage|Yes|424.074 ms|Expected interruption passed|
|[Network](network/events.jsonl)|Network|Yes|417.439 ms|Expected interruption passed|
|[Storage](unexpected/events.jsonl)|Both|No|471.419 ms from first|Migration failed after containment|
|[Storage](control/events.jsonl)|None|No|N/A|Released, deadline missed|

Intervals are supervisor event differences, including intervening work.
They exclude subsequent verification and cannot bound recovery time.

In the [unexpected case](unexpected/result.json), a temporary
[client patch](unexpected/silent.patch.gz) suppressed both successful
replies. The controller ran with fault injection unset. It returned
failure even after confirming closure. The management input digest
differs for that trial. The controller and guest worker executable
digests matched across all four runs. After regression tests the
default Cargo path referenced a different executable. The original
acquisition binary still matched the [saved digest](post-test.sha256)
in the Cargo dependency directory. Use the live-runner records for
trial identity.

In each failure, owner and start remained at epoch two. Linearizable
reads returned two retired grants. Both services denied repeat closure
and old and new requests. Public TCP returned EOF. Neither sequence
advanced during the refusal probes. Each run blocked 13 old guest
writes and accepted zero destination guest operations. The guest
controller had committed locally but never received remote release.
It aborted before writer admission and dispatch. The final volume
matched the frozen digest. Guardians at both layers reported zero
remaining children and scratch removed. The captures omit launch
commands and preserve selected events and SSH transcripts.

The [control](control/transfer.json) passed the guest functional
checks. Dispatch was at 6745 ms and the application receipt at
8681635 µs from cut entry. The final stop through dispatch upper
bound was 2930323 µs and total transfer was 31066043 µs. No clock
sample went backwards. This fails [issue 556](https://github.com/jordanhubbard/agentos/issues/556).

## Reproduce

Use the [isolated lab prerequisites](../grant-retirement/#reproduce)
and disposable checkout. Run these commands separately. Expect Make
status 0 for each missing-reply trial and status 2 on a deadline miss.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
cargo xtask fetch-guest --profile buildroot.toml
for first in storage network
do
  AOS_RESOURCE_INTERRUPT=missing AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
env -u AOS_RESOURCE_INTERRUPT AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

For the unexpected case only, apply the following change in the disposable
checkout. Repeat the last command above. Require status 2 and the
specific unconfirmed grants error in result.json. Reverse the patch
after the trial.

```sh
patch=docs/qualification/dec26/missing-grants/unexpected/silent.patch.gz
gzip -dc "$patch" | git apply -
env -u AOS_RESOURCE_INTERRUPT AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
gzip -dc "$patch" | git apply -R -
```

The [component tests](unit.log.gz) cover status, truncation, refusal
and duplicates. The [nine replay tests](replay.log.gz) include changed
or invented replies, a missing observation, altered grant keys, invalid
closure, release and dispatch. The [full regression](all.log.gz) passed
625 tests with 33 ignored using cargo test --locked --offline -p xtask.
[make test-host](host.log.gz) used the [pinned client](../cm5-join/remoteos-sdl.digest).
Formatting and [policy checks](policy.log.gz) passed. The OS gate was
not run. These results apply to the management and migration lab.
