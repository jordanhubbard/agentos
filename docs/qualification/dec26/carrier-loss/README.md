# Local stop on management carrier loss

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Acceptance criteria](criteria.txt) · [Build inputs](versions.txt) ·
[Previous partition results](../closure-partition/)

The older partition trial left a management writer active on one
resource until SSH returned. The live lab now separates the recorded
grant from local permission to use it. The
[service](../../../../tools/management/custody.c) checks management
carrier and the down count after receiving a request and before
admitting it. This includes the [guest operations](../../../../tools/management/guest_io.h)
and public record delivery. A change in the counter also covers
reported edges between requests. Loss or an invalid sample stops
both epochs, clears the public record and syncs storage. The process
will refuse new grants for the rest of its life. It can still withdraw
the recorded grant using its own conditional transaction.

After both epoch two grants and before guest release the supervisor
kills the arbiter VM and disables the first resource's management NIC
through QMP. Each resource has separate private data lanes. The peer
can retire independently. After the SSH failure Beta uses its provisioned
TLS identity to query both services, attempt a last-sector write and
read, send a frame and request publication. Each operation must receive
an explicit refusal. A separate public connection must see EOF. The
supervisor repeats these checks either after another SSH deadline or
immediately after link restoration, before reconciliation.

A persistent outage leaves the guest stopped and one live quorum
record. The test reports null for aggregate active state and names
the unresolved resource. Only the reachable peer supplies counters.
The harness success means the injected failure was observed. It
authorizes no release. After reconnection the
[supervisor](../../../../xtask/src/qualification/quorum/remote/resources/live/closure.rs)
requires effective epoch zero and authenticated confirmation of the
inhibited epoch two before retrying retirement. A second quorum
snapshot must confirm closure. Follow the
[operator procedure](../grant-retirement/#operator-response)
for any uncertainty.

## Scope and reproduction

Seven KVM management VMs and two Cortex-A57 virt-10.2 TCG boards
shared one Linux host. The AArch64 Buildroot workload had 512 MiB.
The volume comparison covers the 64 MiB guest region after the
4 MiB management prefix. This test trusts the host and Linux
management environment. It measures responses at the probe times.
It cannot bound link event delivery, cancel an already admitted
operation, detect routed partitions with carrier up or establish
durable inhibition across reboot. No hardware fencing or physical
isolation result follows.

Use the [lab prerequisites](../grant-retirement/#reproduce) in a
disposable checkout with the pinned management dependencies, SDK,
NBD tools and etcd clients. Host regression used CPUs 16–23 during
part of the first setup.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
cargo xtask fetch-guest --profile buildroot.toml
for mode in isolate partition
do
  for first in storage network
  do
    AOS_RESOURCE_INTERRUPT="$mode" AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
  done
done
env -u AOS_RESOURCE_INTERRUPT AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

## Observations

Times in seconds from QMP link down to the supervisor's observations.
The second probe in the restored cases follows link up and precedes
the first retry. Each row represents one run.

|First resource and fault|First denial|Second denial|Final snapshot|Quorum result|
|---|---:|---:|---:|---|
|[Storage held down](storage/events.jsonl)|10.608|21.282|21.303|Storage live, network retired|
|[Network held down](network/events.jsonl)|10.611|21.367|21.416|Network live, storage retired|
|[Storage restored](heal-storage/events.jsonl)|10.612|11.140|12.036|Both retired|
|[Network restored](heal-network/events.jsonl)|10.564|11.090|11.807|Both retired|

All four outer scenarios passed. The four guest runs ended with
`remote release interrupted` as required. The source exited, the
destination never dispatched and the final guest volume matched the
source digest. Each first snapshot at revision 15 had one live and
one retired record. Both restored trials ended at revision 16.
Both persistent trials stayed at revision 15. No harness reported
remaining children or retained scratch. The archived event streams
select phase, action, transaction and principal records. SSH error
logs have trailing whitespace removed. Empty stdout from failed
SSH processes is intentional.

## Ordinary migration and regressions

The [ordinary guest](ordinary/guest/result.json) passed. The
[outer run](ordinary/result.json) failed the five-second application
deadline. [Dispatch took 4,801 ms and the reply took 6,420,111 µs](ordinary/transfer.json).
One control gives no estimate of the cost of carrier sampling.
[Issue 556](https://github.com/jordanhubbard/agentos/issues/556)
remains open. All five runs recorded the same management manifest
and live-runner digest shown in the events. The versions file records
the base commit and acquisition inputs. Cargo replaced the local
debug binary during subsequent regression testing.

* [Host suite](host.log.gz) passed with `make test-host` and
  [pinned SDL](../cm5-join/remoteos-sdl.digest).
* [Focused tests](unit.log.gz) passed with
  `cargo test --locked --offline -p xtask --lib resources::live`.
* [Replay](replay.log.gz) passed 12 tests with
  `cargo test --locked --offline -p xtask --test live_fence`.
* [Full suite](all.log.gz) passed 630 tests with 33 ignored using
  `cargo test --locked --offline -p xtask`.
* `cargo fmt -p xtask -- --check` and
  [policy](policy.log.gz) via `make GUEST_OS=none policy-check` passed.

No new OS gate was run for these management lab changes.
