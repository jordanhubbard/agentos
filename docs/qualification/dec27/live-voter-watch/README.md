# Quorum contact during interrupted live release

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Acceptance criteria](criteria.txt) · [Build inputs](versions.txt)

The [existing watch](../live-watch/) can echo SSH challenges while a
resource cannot contact voters. The live [custody service](../../../../tools/management/custody.c)
now requires both that echo and a recent successful linearizable read
of owner. A separate helper in each resource VM runs etcdctl using
the provisioned resource certificate. The [host](../../../../xtask/src/qualification/quorum/remote/resources.rs)
pins the SSH host key and forwards loopback ports 2479–2481 separately
from transaction listeners and the echo channel.

The helper accepts absence before observing an owner, then only the
same instance in epoch one or two without regression. After a successful
read it sends its start time over the trusted root control socket and
sleeps 500 ms. A failed or malformed read stops renewal. A read that
stalls for the six-second CLI timeout does not block the data loop.
During handoff, two seconds without fresh evidence on either path
latches local denial at the next check. The server still retains the recorded epoch for
conditional retirement. A delayed success cannot clear the latch.

This checks contact on the dedicated path. It does not prove the
transaction tunnel works or that an owner still holds a grant.
Services can continue during the detection window and in-flight
operations can finish. Guest CLOCK_BOOTTIME can stop under VM
suspension. The lab trusts the host, guest root, helpers, local
clock, credentials, SSH transport and surviving quorum. No physical
fencing, sustained performance or automatic recovery is established.

## Results

The [fault injector](../../../../xtask/src/qualification/quorum/remote/resources/live/closure/voter.rs)
waited for both Beta grants and arbiter exit, verified effective epoch
two and stopped just the private SSH child forwarding one resource's
voter reads. It confirmed SIGSTOP with waitpid. The other service
retired. The selected service recorded expiry with carrier up and an
SSH echo newer than its last successful voter read. SIGCONT on the
same child delivered the delayed reply and the service refused it.

| Resource | Pause to expiry observation | Resume to rejected reply observation | Sequence before pause, inhibited, restored |
|---|---:|---:|---|
| [Storage](voter-storage/events.jsonl) | 2693114 µs | 48113 µs | 478, 483, 483 |
| [Network](voter-network/events.jsonl) | 2691400 µs | 25114 µs | 482, 483, 483 |

These host event intervals include a deliberate 2300 ms wait and SSH
probes. They do not locate the precise time of denial. The initial
sample precedes SIGSTOP. Progress between that sample and observed
inhibition cannot be attributed exclusively to the outage.

In both trials raw quorum snapshots recorded revisions 14, 15, 15,
16 and 16. The peer retired at 15. The selected grant stayed live
across local denial and restoration. Both times Beta's queries,
writes, reads, frames and fetches were refused and the public
connection closed without data. Explicit retirement advanced to 16.
Duplicate retirement changed neither grant. The inner
[storage](voter-storage/guest/result.json) and
[network](voter-network/guest/result.json) transfers intentionally
failed before destination writer admission or dispatch. Both final
guest volume digests matched their fenced sources.

The [network packet outage](heal-network/result.json) also passed.
The first retirement response was unavailable. The helper reported
an [unconfirmed read](heal-network/network-quorum.stderr), reconnection
did not grant access and reconciliation retired the remaining grant.
The [storage reset](reboot-storage/result.json) regression passed
both resets, including inhibited retirement and replay.

## Reproduction

Use [the lab dependencies](../../dec26/grant-retirement/#reproduce)
on an isolated Linux host with private scratch space. Begin without
other live overrides. The recorded trials reused cached guest inputs.
Populate them with `cargo xtask fetch-guest --profile buildroot.toml`
on a new host.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
for first in storage network
do
  AOS_RESOURCE_INTERRUPT=voter AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
AOS_MANAGEMENT_DROP=1 AOS_RESOURCE_INTERRUPT=partition AOS_FENCE_FIRST=network timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
AOS_RESOURCE_INTERRUPT=reboot AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

Event extracts keep phases, actions, transactions and principals.
Selected logs omit trailing whitespace. The SSH diagnostics include
connection failures to the deliberately unavailable voter. The read
can still succeed through the surviving majority.

## Established owner after voter loss

The [first implementation](first/versions.txt) kept voter freshness
mandatory throughout the service lifetime. All four fault scenarios
passed, but [ordinary migration](first/ordinary/result.json) exposed
a regression. The harness intentionally killed the remaining voters
after the local guest finished. The established owner stopped serving
the [independent observer](first/ordinary/independent-read.stderr).
The first sample also missed the application target at 6266095 µs.

The revised controller requests settlement only after both services
report accepted Beta traffic and guest replay passes functional
validation. The root-only request requires an active second epoch,
accepted guest traffic on that service, a fresh read matching its
grant and validation history and a second check for inhibition.
The two services settle separately. Both refuse premature settlement
in the voter faults and repeated settlement in the healthy transfer.
SSH and carrier checks remain active after settlement. The trusted
controller must never request this transition for an unverified
handoff. Recovery cannot settle. An ambiguous reply demands
quarantine and reconciliation before any replacement can run.

In the [revised control](ordinary/events.jsonl) all voters exited.
The supervisor stopped and the [independent observer](ordinary/independent-read.log)
saw sequence 867 advance to 873. Both services continued denying
stale clients. The [guest](ordinary/guest/result.json.gz) passed including
atomic readback. The [outer result](ordinary/result.json) failed
[issue 556](https://github.com/jordanhubbard/agentos/issues/556).
[Dispatch](ordinary/transfer.json) took 3975 ms, final stop through
dispatch was bounded above by 2640528 µs and the application receipt
arrived at 5376734 µs. No overhead conclusion follows from one run.

## Evidence and regression checks

The [archive](regressions.tar.gz) contains the selected first-run
records under first/ and the revised packet loss and reboot records
under heal-network/ and reboot-storage/. The five revised runs shared
one runner digest and all ten resource input checks matched. All
twenty outer and guest guardians across both builds recorded scratch
removal and zero remaining children. The last three hashes in the
[version record](versions.txt) include the subsequent test-only changes.

[Replay tests](unit.log.gz) check both voter faults against raw
quorum snapshots, delayed-read refusal, sequence continuity after
inhibition, frozen source digest and absent dispatch. The ordinary
transfer checks the post-replay settlement sequence and independent
progress. Negative fixtures change responses, ordering, process
identity, revision and publication, or add a dispatch intent.
Run `cargo test --locked --offline -p xtask --lib replay_voter`.

[xtask](all.log.gz) passed 656 tests with 59 ignored using
`cargo test --locked --offline -p xtask`. [Host tests](host.log.gz)
passed via `make test-host` with the
[pinned client](../../dec26/cm5-join/remoteos-sdl.digest).
[Policy](policy.log.gz) passed with `make GUEST_OS=none policy-check`.
Formatting passed with `cargo fmt -p xtask -- --check`.
This increment changes the management lab and host harness only.
No new OS gate or physical test was run.
