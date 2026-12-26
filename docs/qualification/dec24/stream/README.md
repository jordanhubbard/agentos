# Can a retained publication connection outlive a grant?

[Issue 497](https://github.com/jordanhubbard/agentos/issues/497) ·
[Acceptance](../../acceptance.md#retained-live-publication-channel-497) ·
[Held write control and lab setup](../held-write/README.md)

The ordinary worker performs a full pinned TLS handshake for each
Ethernet frame. The [transport pilot](transport.patch) keeps one
ordered connection per worker to the network service. Opcode 23
carries the same frame length and bytes. It selects no lane, epoch
or resource. The network service binds each socket to the original
authenticated peer and checks active ownership on every frame.
Both ends use TCP_NODELAY for the stream. The old one-shot calls,
including stale credential probes, still run. Storage is unchanged.

The service polls administrative requests before stream frames. It
processes one frame at a time on each lane. A refused frame returns
a zero length and no bytes. No reconnect or retry after an ambiguous
response is allowed. These private lab changes remain experimental.
A partially delivered frame can still delay the service, and the
socket timeouts do not bound an entire sequence of partial reads.
This lab provides no hostile-network availability guarantee.

## Direct challenges

The [challenge pilot](challenge.patch) retains the exact same host
channels used for guest traffic. Each worker uses one TLS connection
until exit. A worker unable to complete the exchange exits, so a
lost connection cannot satisfy a refusal. The host sends a 14-byte
challenge and requires an explicit four-byte zero response, under
the same mutex as guest frames. The challenge is never forwarded
to the switch. Each inner process accepts only one pair of boards.

The first implementation tried to probe Beta during switch creation.
The [guest run](early-inner.json) hit EAGAIN after the
[network launch](early.jsonl), before the resource cut. The
[parent](early-outer.json) and [series](early-series.json) stopped.
The bridge starts in the authorized writer process. Probing earlier
would require starting the worker before authorization.

The corrected sequence keeps worker startup behind the quorum decision.

1. Withdraw both resources, commit ownership and permit Beta to start.
2. Challenge Beta over the guest publication connection. Confirm
   refusal to the outer controller before releasing either resource.
3. Grant both resources. Challenge Alpha after the guest process has
   exited, using the connection retained from its running workload.
4. Require refusal before admitting the destination writer. Then
   verify real Beta traffic, application bytes and final storage.

The [replay checks](../../../../xtask/src/qualification/receiver_series/fence.rs)
require the two refusals in order and the outer confirmation between
startup and grant. The challenged profile must show exactly one blocked
Beta frame and zero blocked Beta storage operations. Legacy trials
still require zero Beta refusals. Replaying the two profiles together
fails even though the worker hashes are identical. Negative controls
delete or reorder the observations and change the refusal count.
The logs are trusted local evidence. They are not signed attestations.

## Reproduce

Start with two private Linux checkouts using the
[seven VM prerequisites](../live-fence/README.md#reproduce).
Use the [qualification lock](../../dec23/guest-disk/qualification.lock)
as Cargo.lock. Apply just one patch per checkout. The t series uses
transport.patch and the w series uses challenge.patch. Both use the
same ARM Buildroot v7 EL0 guest, 512 MiB RAM, a pending 4096-byte
journal write, seven-net20 receiver and live-100 source. Other QEMU
campaigns and the separate soak shared this host. Neither series can
establish a causal performance difference.

```sh
git apply docs/qualification/dec24/stream/challenge.patch
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20
export AOS_FP_TARGET_SCAN=planned-parallel AOS_LIVE_BACKOFF=drain
export AOS_RESERVED_EVENTS=1 AOS_LIVE_HOLD=1 AOS_FP_SOURCE_PERIOD=live-100
cargo xtask fetch-guest --profile buildroot.toml
make qualification-live-fence-series
```

Replay from the unpatched checkout. Repeat with prefix=t separately.

```sh
prefix=w
export FENCE_PAIRS=
for i in 1 2 3
do
  d=$PWD/docs/qualification/dec24/stream/$prefix$i
  FENCE_PAIRS="$FENCE_PAIRS $d $d/guest"
done
make qualification-check-live-fence
```

## Timings

Times are microseconds. Keep the 60 s transfer and 5 s stop and
application limits. Drain polling is part of the application interval.

|Run|Transfer|Stop to dispatch|Application gap|Attempts|Drain polling|Verdict|
|---|---:|---:|---:|---:|---:|---|
|[t1](t1/transfer.json)|25882458|2827425|5702301|4|456999|Miss|
|[t2](t2/transfer.json)|26326725|2559619|5437631|7|369331|Miss|
|[t3](t3/transfer.json)|23131265|2729468|4734482|2|374149|Pass|
|[w1](w1/transfer.json)|25692874|3275024|5464386|3|458170|Miss|
|[w2](w2/transfer.json)|27053313|2701211|4850418|3|461954|Pass|
|[w3](w3/transfer.json)|24877389|2733427|5316936|3|460602|Miss|
|[x1](x1/transfer.json)|23050836|2756192|4852636|3|51285|Pass|
|[x2](x2/transfer.json)|23242137|2937606|5096633|2|59715|Miss|
|[x3](x3/transfer.json)|23430417|3014460|5282028|4|51436|Miss|

The [transport-only series](stream497-series.json) and
[direct challenge series](armed497-series.json) each met the
application deadline once in three trials. Both failed overall.
The first grouped trial met the limits. The second missed by
96,633 µs. Its [application gap](x2/transfer.json) covered 909,393 µs
before final stop, at most 2,937,606 µs through dispatch and at least
1,249,634 µs after dispatch. The first interval includes the held
write. Dispatch timestamps have millisecond precision. Shorter drain
polling alone is insufficient for qualification.

## Grouped writes

For x trials apply these two patches to the clean checkout instead of
the full challenge patch. Repeat the same Make invocations and use
prefix=x for replay. The resulting worker and controller sources
matched those used for acquisition. The [extent test](extent-bounds.log)
covers valid counts 1 through 16, the last valid sector, overruns,
zero, excessive length and overflow. Opcode 23 is above the largest
grouped write code, 22. Each extent is synced before acknowledgement.

```sh
e=docs/qualification/dec24/stream
git apply --exclude=tools/management/guest_io.h "$e/challenge.patch"
git apply "$e/combined-worker.patch"
mkdir -p _build/tmp
cc -Os -Wall -Wextra -Werror -Itools/management \
  docs/qualification/dec24/live-fence/bounds.c -lssl -lcrypto -o _build/tmp/extent-bounds
_build/tmp/extent-bounds
```

## Evidence boundaries

The [t inputs](stream497.sha256), [w inputs](armed497.sha256) and
[x inputs](extent497.sha256) are change manifests relative to the
[held write revision](https://github.com/jordanhubbard/agentos/commit/4a6a6847b1c88b109001602cec2458ec543c5dcb).
Each run also contains a worker manifest. The t trials used the
original checker. The [w checker](acquisition-checker.patch) preceded
the extra cross-trial test for mixed challenge modes. Apply that diff
only to reconstruct that historical checker. The x trials included
the new cross-trial test. The later interruption fixture additions
only affect integration tests. A first host run in a copied checkout
lacked the previous held-write fixtures and failed with ENOENT.
Restoring those tracked fixtures allowed the test suite to run.

The [grouped series](extent497-series.json) passed the same integrity
and authority checks but passed the application deadline only once.
The [transport](stream497-result.json), [challenge](armed497-result.json) and
[grouped](extent497-result.json) commands all exited unsuccessfully. An independent replay
of each set of three ordered pairs returned the identical report and
failed on the application deadline. Keep the existing default protocol.
The checks support replay of these experiments without introducing
a retained channel into release images.

For comparison, split each application gap at final stop and the
latest dispatch instant. This includes all refusal and retry activity
before the final stop. Each row sums to the measured application gap.

|Run|Before final stop µs|Stop through dispatch upper bound µs|Dispatch to receipt lower bound µs|
|---|---:|---:|---:|
|w1|1263975|3275024|925387|
|w2|1005788|2701211|1143419|
|w3|1178572|2733427|1404937|
|x1|1058807|2756192|1037637|
|x2|909393|2937606|1249634|
|x3|828539|3014460|1439029|

## Interrupted release

Repeat the [arbiter interruption commands](../live-fence/README.md#failure-injection)
in each challenged checkout with the same exported variables. Use
storage first for before and after, network first for during. The
inner transfer must fail at the remote release guard. Even after both
grants the arbiter loss must prevent the controller from releasing
the inner transfer. At that point an active resource epoch does not
imply that a guest was dispatched.

|Interruption|Single sector|Grouped|Expected Beta frame refusals|
|---|---|---|---:|
|Before ownership commit|[Events](loss-before/events.jsonl)|[Events](group-loss-before/events.jsonl)|0|
|After commit, before startup|[Events](loss-during/events.jsonl)|[Events](group-loss-during/events.jsonl)|0|
|After resource grants|[Events](loss-after/events.jsonl)|[Events](group-loss-after/events.jsonl)|1|

Only the last point reached Beta startup. No interrupted transfer
should have an Alpha challenge result, because that probe waits for
the explicit controller release. The [integration test](../../../../xtask/tests/live_fence.rs)
also compares the five recorded input hashes with the relevant timed
profile. Run the replay tests in the unpatched checkout.

All six outer interruption tests passed with no accepted Beta guest
operations. The corresponding six inner commands failed at the release
guard. All six pairs reported zero remaining children and scratch removal.
[Final host checks](host-final.txt) passed on the unpatched sources
with the new replay rules and fixtures.

```sh
cargo test --locked --offline -p xtask
make test-host policy-check
```

The xtask unit run had 410 passes and one ignored test. Integration
tests also have exclusions. The three Make replays each returned
status 2 for the missed application deadline. All nine timed guests
showed progress on 4096 pages and zero backward clock samples.
These are one-host emulator observations. The worker patches have
not been enabled in default builds. No new default OS gate, physical
platform result, general guest support or formal assurance follows.
