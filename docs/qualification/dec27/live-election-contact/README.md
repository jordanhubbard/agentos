# Source admission after a lab voter election

[Issue 603](https://github.com/jordanhubbard/agentos/issues/603) ·
[Acceptance criteria](criteria.txt) · [Versions and digests](versions.txt) ·
[Trust boundary](../../../TCB.md)

## Diagnosis and decision

The [two failed starts](../live-peer-contact/) reached the guest
prompt and the host driver reported TX completion. The publication
relay then read a zero frame length. Its peer returns zero when
the source lacks effective publication authority. Both network
quorum logs reported leader change and expired watches. Without
the mandatory authorization reply, no frame can reach the gateway.
These observations localize those losses to admission on the
publication path. The old runs lack exact expiry timestamps.
They do not establish why every historical ping failed.

In the outer loopback live lab only, change all three etcd 3.5.16
members from 100 ms heartbeats and 1000 ms election timeout to
50 and 500 ms. See [upstream timing guidance](https://etcd.io/docs/v3.5/tuning/).
The aim is to leave room for election, the existing 500 ms polling
delay and mTLS read latency inside the unchanged two-second cutoff.
Scheduling delays or further elections can still exceed that window.
Shorter elections can cause unnecessary churn on slow links. This
setting is unqualified for physical networks.

After the elected leader is killed and replacement leadership and
ownership are checked, [each resource](../../../../tools/management/custody.c)
must report effective epoch one and a successful linearizable read
started after its local query began. The read-only [admission check](../../../../xtask/src/qualification/quorum/remote/resources/admission.rs)
cannot extend authority or clear an expiry. Peak age is the maximum
sampled difference between the daemon clock and the start of the
last credited read since monitoring began through that check. It
includes inter-poll delay. Election time includes leader identification,
SIGKILL, wait, post-election readback and term verification.

The [relay](../../../../xtask/src/qualification/handoff/lanes.rs)
records one outbound gateway echo and one inbound reply on the
source stream after the returned bytes match and forwarding succeeds.
It records directions only. Each frame still passes through the
authenticated publication service. The board still runs the same
three-ping console command. The markers do not check ICMP checksums,
match sequence numbers or substitute for the guest proof.

## Results

The [fault trial](trial-cut-network/events.jsonl) terminated only
the publication VM's voter tunnel after leader replacement. The
network daemon latched denial at a sampled 2033 ms and reported
effective epoch zero. Storage retained epoch one at 1053 ms.
The supervisor withheld guest launch. This is a quarantine test,
with no resumed guest or grant reassignment.

| Order and attempt | Election µs | Storage / network peak ms | Dispatch ms | Application µs |
|---|---:|---:|---:|---:|
| [Storage 1](trial-one-storage/events.jsonl) | 706397 | 718 / 897 | 4331 | 5739484 |
| [Network 1](trial-one-network/events.jsonl) | 946655 | 1131 / 1177 | 4706 | 6498533 |
| [Storage control](trial-control-storage/events.jsonl) | 1396403 | 1763 / 1611 | 4297 | 5573019 |
| [Storage 2](trial-two-storage/events.jsonl) | 759315 | 746 / 931 | 3726 | 5199627 |
| [Network 2](trial-two-network/events.jsonl) | 766150 | 872 / 866 | 4505 | 6400447 |
| [Network control](trial-control-network/events.jsonl) | 1331760 | 1597 / 1591 | 4625 | 5933439 |

All six cold boots reached the original console marker and both
authorized relay markers. The four candidate starts showed lower
peak contact ages than both controls. Neither control failed the
network check. This small series cannot establish failure probability.
All six guest transfers completed functional checks and atomic
readback. **All six outer runs failed** the five-second application
deadline tracked by [issue 556](https://github.com/jordanhubbard/agentos/issues/556).
No attempt was retried. The fault plus six transfers had thirteen
guardians with scratch removed and zero remaining children.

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
unset AOS_RESOURCE_INTERRUPT AOS_LIVE_ELECTION
AOS_RESOURCE_INTERRUPT=admission AOS_FENCE_FIRST=network timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
for first in storage network
do
  for trial in 1 2
  do
    AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
  done
  AOS_LIVE_ELECTION=control AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
```

Run each invocation independently to retain failures. The table gives
the original order. See gateway.log for the console and relay markers
and guest/source-net.log for serial extracts of the guest VMM,
net_virt and net_pd paths. Serial extracts omit terminal colors.
Voter timing files extract names, versions and intervals from the
three server startup logs. Contact reports are epoch, peak sampled
age in ms and quorum expiry flag. Event extracts retain phases,
actions, transactions and principals. Diagnostics omit trailing
whitespace. All six transfers used one live runner digest. Fourteen
before and after resource manifests matched. The final two version
hashes include subsequent test-only changes.

[Offline xtask tests](all.log.gz) passed 661 with 59 ignored.
Run `cargo test --locked --offline -p xtask --lib replay_source_admission`
for the six guest transfers and fault. Replay compares raw resource
reports and rejects altered voter settings, delayed contact, withheld
authority, missing gateway direction and stripped admission markers.
[Host tests](host.log.gz), [policy checks](policy.log.gz) and formatting
passed. No new physical or kernel qualification is claimed.
