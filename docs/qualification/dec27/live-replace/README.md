# Retirement after a resource daemon crash

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Inputs](versions.txt) ·
[Trust model](../../../TCB.md) · [SSH outage results](../live-watch/)

## Recovery boundary

The [management service](../../../../tools/management/custody.c)
used to require a blank management region when starting storage.
Repeating normal initialization would also forget the previous
process's local inhibition. The live lab now permits one serving
lifetime per VM. Creation of /run/custody.identity requires an
exclusive create. Each daemon holds an exclusive nonblocking lock
for its lifetime. A successor opens the same file without creating
it and compares the exact role, instance and service port before
removing the stale local control socket. Existing disk serial, size
and exclusive-open checks remain in force. Only the permanently
inhibited successor can open an already populated disk.

The recovery process never activates either epoch. Its only allowed
authority transition is conditional retirement of its own recorded
epoch-two grant. It synchronizes storage before issuing the transaction.
It compares owner, start and validation records with the workload,
requires the original start and validation versions and matches the
live version-one grant. It cannot use the cancellation path. The
operator checks both quorum keys in one read-only transaction before
and after the change. Loss of that evidence requires quarantine.

The [fault harness](../../../../xtask/src/qualification/quorum/remote/resources/live/closure/replacement.rs)
runs in one disposable lab on Linux with seven KVM management VMs,
two QEMU Arm boards and a 512 MiB Buildroot guest. After arbiter loss
and before guest release a local management command reads the daemon
PID, opens a pidfd, signals readiness and waits for exit. The daemon
sends itself SIGKILL. Both test cases repeat this sequence after
retirement. Neither the VM nor the quorum restarts.

## Observations

|Resource replaced|Original Alpha guest operations accepted|Both live|Peer retired|Both retired|After second death and replay|
|---|---:|---:|---:|---:|---:|
|[Storage](replace-storage/events.jsonl)|104|14|15|16|16|
|[Network](replace-network/events.jsonl)|46|14|15|16|16|

The four rightmost columns are observed etcd revisions. Both scenarios
rejected duplicate startup while the lock was held, ordinary startup
after death and a mismatched port. The first replacement denied both
clients even while its grant was live. The second refused repeated
retirement. Both refused seal and activation requests, denied queries,
updates, last-sector writes, reads, frames and fetches, and returned
no public record. Alpha's management path was reconnected for explicit
probes. Both clients retained their original data identities. These
requests create new authenticated connections. The source NBD record
separately covers retained write, flush, read and reconnect refusals.

The guest controller intentionally reported interrupted release in
[both](replace-storage/guest/result.json) [cases](replace-network/guest/result.json).
No destination writer or dispatch was observed. Each 64 MiB guest
region following the 4 MiB management prefix matched the source
fence digest after shutdown. The successful outer checks establish
quarantine and conditional retirement only. No replacement guest ran.

The identity file is VM-local. Its contents are trusted and the lock
covers cooperating processes. A reboot or host loss requires separate
fencing and reconciliation. Do not clear the identity to retry.
After missing or conflicting evidence, leave guest access closed and
follow the [quarantine procedure](../../dec26/grant-retirement/#operator-response).
The test does not combine disk corruption with process loss or
establish physical fencing.

## Reproduce

Use [the lab dependencies](../../dec26/grant-retirement/#reproduce)
with a private local scratch directory. Start without other live
overrides. Each invocation builds fresh disposable management images.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
cargo xtask fetch-guest --profile buildroot.toml
for first in storage network
do
  AOS_RESOURCE_INTERRUPT=replace AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
AOS_MANAGEMENT_DROP=1 AOS_RESOURCE_INTERRUPT=partition AOS_FENCE_FIRST=network timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

Event extracts keep phases, actions, principals and transactions.
Selected diagnostics have trailing whitespace removed. Raw quorum
snapshot JSON is preserved. The versions file records the base
revision and live runner source hashes.

## Replay and regressions

The [fixture test](../../../../xtask/src/qualification/quorum/remote/resources/live/closure/replacement/check.rs)
compares the four raw quorum snapshots per run against the ordered
transcript, client refusals and source volume evidence. It rejects
changed death, identity, retirement or probe responses, a changed
final revision and inserted dispatch intent in each trial. Run
`cargo test --locked --offline -p xtask --lib replay_replacement`.
The [first compile](unit-before.log.gz) lacked a collection import.
The [corrected run](unit.log.gz) passed. An earlier C compile required
moving the live flag declaration before the listener setup. The
management programs built with warnings as errors in all four runs.

The first replacement.rs digest covers the live build before the
test module declaration. The last two hashes include that declaration
and its test file. All four runs shared a runner digest. All eight
resource input checks agreed. All outer and guest guardians reported
successful scratch cleanup and zero remaining children.

[SSH packet loss and restoration](heal-network/events.jsonl) passed,
including expiry with carrier up. The [ordinary guest](ordinary/guest/result.json)
passed but the [outer campaign](ordinary/result.json) failed
[issue 556](https://github.com/jordanhubbard/agentos/issues/556).
[Dispatch](ordinary/transfer.json) took 4437 ms. The application
replied at 6519378 µs and the final stop upper bound through dispatch
was 3163108 µs. One live sample cannot measure recovery overhead.

[Host checks](host.log.gz) passed via `make test-host` using the
[pinned SDL client](../../dec26/cm5-join/remoteos-sdl.digest).
[xtask](all.log.gz) passed 652 tests with 59 ignored via
`cargo test --locked --offline -p xtask`. [Policy](policy.log.gz)
and `cargo fmt -p xtask -- --check` passed. This increment changes
only the disposable management lab and its host harness. No new
seL4 OS gate or physical test was run.
