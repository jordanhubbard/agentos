# Live Arm transfer with two independent resource services

[Issue 497](https://github.com/jordanhubbard/agentos/issues/497) ·
[Acceptance](../../acceptance.md#planned-transfer-with-remote-resource-enforcement-497) ·
[Earlier local transfer](../live-repair/README.md) ·
[Earlier cold release](../guest-fence/README.md)

## Decision and scope

Keep the single-vCPU Cortex-A57 QEMU 10.2.1 TCG boards, seL4, 512 MiB
Buildroot guest, arm64-le-v7-el0 export, seven-net20 receiver and
pages workload. Add two resource services behind the existing x86-64
KVM management lab. Keep the local migration quorum, source NBD
revocation and destination PID check. The resource quorum independently
checks a separate two-epoch ownership record for this disposable pair of worker
VMs. Both authorities must permit guest execution with writable I/O.
A shared writable host file would let a stale endpoint bypass the
resource checks. A new guest boot would discard the open connection.

```mermaid
flowchart LR
  A[Arm source] --> S[Local source NBD]
  B[Arm receiver] --> T[Local target NBD]
  S -->|write through| W1[Alpha worker]
  T -->|write through| W2[Beta worker]
  A <-->|frame relay| W1
  B <-->|frame relay| W2
  W1 -->|pinned TLS| D[Storage VM]
  W2 -->|pinned TLS| D
  W1 <-->|pinned TLS| N[Publication VM]
  W2 <-->|pinned TLS| N
  N <-->|approved frames via relays| H[Private QEMU switch and HTTP peer]
  D --> Q[Resource quorum]
  N --> Q
  R[Arbiter VM] --> Q
```

The existing private switch terminates the emulated WAN. The relay
sends the entire Ethernet frame through its worker and the publication
VM. It forwards only a complete, matching reply. A zero, oversized,
changed or incomplete reply closes the path. The worker's private
serial channel retains the lab name guest-http. In live mode it carries
length-prefixed Ethernet in both directions. The TCP endpoints remain
in place during the board switch. The host, switch and relays can see
traffic. A frame already approved can remain in flight.

The [NBD plugin](../../../../tests/platform/epoch_provider.c) connects
lazily on the first admitted write. The worker sends writes to a fixed
64 MiB volume after a separate 4 MiB synthetic ownership journal.
The service checks the credential and syncs the extent before replying.
Only then may the plugin sync the local file and acknowledge the guest.
Reads use private local copies, including standby validation. A partial
operation or lost reply can leave a durable remote prefix. There is no
distributed commit across copies or restart reconciliation. Offline
comparison covers all 64 MiB, including gaps. No passthrough, external
WAN, cross-ISA, disk-free restore or hardware isolation claim follows.

## Release sequence

1. Partition Alpha's management link. Preserve its data links. Remove
   both proposing controllers and an elected voter. Check the older
   owner against the surviving quorum. Prepare four private SSH sessions.
2. Run the ordinary migration workload. At the final local source
   revocation, request remote withdrawal. Overlap these checks with
   the remaining copy. The arbiter must refuse a partial proof.
3. Each service first disables Alpha, then publishes its own proof.
   It refuses repeat withdrawal, rollback and premature activation.
   The arbiter checks both proofs before owner replacement. Beta must
   obtain its unique start. Each service independently consumes its
   grant. Only both confirmations permit the waiting receiver to
   acquire its local write credential. Replay and duplicate operations
   must fail.
4. The old worker continues submitting requests with valid credentials
   after withdrawal. Check rejected writes, reads and publication at
   the services, plus permitted guest operations in both epochs.
   Compare the remote disk after shutdown with the final destination
   readback. Preserve the resumed application, timer, pages, network
   and writer observations and the event order.

The control path still trusts the Linux host, local filesystem and
fresh private scratch, QMP, root SSH and relays. The host can impersonate
a worker by taking its socket. One owner change is supported per lab
instance. A remote grant cannot override a local refusal. A failure can
leave the workload unavailable. The old worker survives. The old
guest board is reaped during planned transfer. This does not prove
recovery after loss of the common host.

## Reproduce

Use a private local checkout with the [management prerequisites](../remote-fence/README.md#reproduce),
[storage packages](../../volume.md#exercise-storage-side-revocation)
and [Arm receiver setup](../../receiver.md#planned-parallel-validation).
Use the December 23 qualification lock, a four-board Microkit SDK and
private scratch under /var/tmp. The measurement host also ran the
Arm soak. Separate concurrent builds into separate clones.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20
export AOS_FP_TARGET_SCAN=planned-parallel
cargo xtask fetch-guest --profile buildroot.toml
for order in storage network storage
do
  AOS_FENCE_FIRST=$order timeout -k 20 1050 make qualification-live-fence
done
```

Each run prints the resource evidence path. transfer.log contains the
nested guest evidence path. Supply these inner paths to
`FP_RUNS="..." make qualification-check-live-migration`. Require at least
three unique runs and a shortened context retry. Archive every miss.
The guest deadline is strictly below 5 seconds for both the application
reply and upper stop-through-dispatch bound. The copy through reply
must take less than 60 seconds. The application interval includes
retries before the final successful stop. The resource interval
overlaps transfer and is not the guest pause.

## Failure injection

```sh
for point in before during after
do
  order=storage
  if test "$point" = during
  then
    order=network
  fi
  AOS_RESOURCE_INTERRUPT=$point AOS_FENCE_FIRST=$order timeout -k 20 1050 make qualification-live-fence
done
cargo test --locked --offline -p xtask --test live_fence
```

The parent kills the arbiter VM at the specified point and withholds
the final release. It signals an explicit abort to the local transfer.
In every case the inner run must fail at that guard while the outer
run must pass. Both local and remote services can be ahead of the guest.
The observer reads the owner, start and both grants back from quorum,
queries both services, checks source exit and rejects any new writer.
The remote guest region must match the frozen source hash after shutdown.

|Arbiter lost|Quorum owner|Remote services active|Guest dispatch|Outcome|
|---|---|---|---|---|
|After two withdrawals, before owner change|Alpha|Neither|Withheld|[Pass](interrupt497before/events.jsonl)|
|After owner change, before start|Beta|Neither|Withheld|[Pass](interrupt497during/events.jsonl)|
|After both grants, before local writer release|Beta|Beta|Withheld|[Pass](interrupt497after/events.jsonl)|

The last case permits the separate Beta journal writer while guest I/O
remains blocked. Earlier cases can leave a committed local import with
no remote authority. The trial discards these private environments.
It establishes refusal, without a restart or availability guarantee.
[Replay](../../../../xtask/tests/live_fence.rs) also rejects missing
records and unexpected dispatch. Each directory contains the outer
result, filtered resource events, input hashes, and a guest directory
with the independent result and phases. Successful guest transfers
also retain the guest replay inputs. Times in different processes
use separate monotonic origins.

## Development failures

* [Sequential release](live497a/events.jsonl) took 9.346124 seconds
  from cut observation through release. The [block receiver](live497a/guest/block-receiver.stderr)
  timed out and the [source side](live497a/guest/result.json) reported
  a broken pipe. No destination writes occurred. Prepare sessions
  before the cut, move voter failover before the workload, overlap
  release with the copy and check the grant before writer admission.
* [First overlapped run](live497b/events.jsonl) reached the guest
  [callback](live497b/guest/result.json) in 4.566260 seconds.
  The remote transaction took 284058 µs. A missing second early probe
  failed the outer assertion. Restore that probe before preparing the
  new owner. Keep the expectation of two refused attempts.
* [Reverse order](live497c/transfer.json) took 27.681785 seconds with
  an upper stop bound of 2.944438 seconds and 6.020478 seconds to
  callback. The [remote service events](live497c/events.jsonl) show
  a 228915 µs grant interval, 124 stale writes, 124 stale reads,
  124 stale frames and matching final storage. The deadline failed.
* The original injection option collided with the local migration
  fault selector. [Before](live497before/guest/result.json),
  [during](live497during/guest/result.json) and
  [after](live497after/guest/result.json) failed validation before a
  cut. The resource selector now has its own name.
* [Single-sector](ls4971/guest/events.jsonl) and [grouped](lg4971/guest/events.jsonl)
  attempts with context backoff each observed 9652 bytes in data
  segments for an 8192-byte remainder. The extra 1460 bytes are
  consistent with TCP retransmission. The retained trace omits
  sequence numbers. No unambiguous timing breakdown could be made.
  Both campaigns stopped at the first functional failure. The gate
  keeps the exact byte check.

## Timed pilots

The first [storage-first drain run](sd4971/transfer.json) completed
the remote and local checks with one shortened retry. No drain wait
was necessary in this run. This demonstrates a single transfer, with
series coverage and stability tracked separately. The source worker
saw 132 rejected reads, 132 rejected writes and 132 refused frames
after losing access. No Beta operation was denied. Read the
[paired service events](sd4971/events.jsonl) with the independent
[guest result](sd4971/guest/result.json). The final volume digest
matches the destination-revoked record in the guest event stream.

The [grouped-write pilot](ld4971/transfer.json) waited 1321 ms for the
initial busy generation. The application took 5.709559 seconds.
The complete disk still matched. The host-side availability of
a drain observation does not establish an idle device. The controller
retries the actual export after observing a new generation.

Use a dedicated checkout per variant. Keep AOS_LIVE_BACKOFF unset
for the original context policy, including the interruption tests.
Set it to drain for the timed drain trials. The existing polling,
attempt caps, retry and cost gates remain active. The optional
[grouping patch](group.patch) uses operation codes 7 through 22
for one to sixteen sectors at a time. Every request verifies the
active lane, bounds, sync and reply. Each accepted counter then
counts requests instead of sectors. Only the lab worker and the
storage service use this format. The [source patch](source.patch)
additionally enables the earlier three block bindings on the source
with the same 1% share per service. Keep both patches out of the
default binaries.

```sh
export AOS_LIVE_BACKOFF=drain
# sd runs use the standard source and sector exchanges.
# For lg (context) and ld (drain), and for lb (drain), apply grouping.
git apply docs/qualification/dec24/live-fence/group.patch
mkdir -p _build/tmp
cc -Os -Wall -Wextra -Werror -Itools/management docs/qualification/dec24/live-fence/bounds.c -lssl -lcrypto -o _build/tmp/extent-bounds
_build/tmp/extent-bounds
# Only for lb runs, also enable the shorter source period.
git apply docs/qualification/dec24/live-fence/source.patch
export AOS_FP_SOURCE_PERIOD=live-block
```

The extent bounds test passed for sizes 1 through 16 including the
last valid offset. It also rejects zero, oversized, out-of-range
and wrapping input. It tests the range function alone. Use the actual
transfer trials for service and disk results.

## Regression scope

Start from 20165e8a6c with the changes in this submission. The
[host inputs](host-inputs.sha256) identify the runtime overlay.
[Host results](host.txt) cover `cargo test --locked --offline -p xtask`
and `make test-host policy-check`. The [cold takeover](cold-regression.json)
used `make qualification-guest-fence` with storage withdrawn first.
The standard [make gate results](gate.txt) cover 25 Arm, 10 x86 and
10 RISC-V checks. The [gate inputs](gate-inputs.sha256) preceded the
rename from AOS_LIVE_FAULT to AOS_RESOURCE_INTERRUPT and the optional
AOS_LIVE_BACKOFF selector. Neither option is set by the standard gate.
These checks do not exercise the combined profile. Each trial directory
has a separate inputs.sha256 for the changed runtime sources.

## Timed observations

All intervals below are microseconds. Stop is the upper bound through
dispatch. Application measures the gap through the reply. Polls counts
completed drain observations. Each listed complete transfer advanced
all 4096 pages, recorded zero backward clock samples and matched the
remote volume. A timing miss still fails qualification.

|Trial|Transfer|Stop|Application|Shortened retries|Polls|Deadlines|
|---|---:|---:|---:|---:|---:|---|
|[sd4971](sd4971/transfer.json)|28060630|2789587|4320522|1|0|Pass|
|[sd4972](sd4972/transfer.json)|26604698|2830063|4085567|2|0|Pass|
|[sd4973](sd4973/transfer.json)|32704127|3230135|5740391|1|1|Miss|
|[ld4971](ld4971/transfer.json)|24926873|3053268|5709559|1|1|Miss|
|[ld4972](ld4972/transfer.json)|22761021|2883797|4397054|2|0|Pass|
|[ld4973](ld4973/transfer.json)|26904999|2985230|4410318|1|0|Pass|

The [shorter source period](lb4971/guest/events.jsonl) again saw
9652 inbound HTTP bytes. The [guest replay](lb4971/guest/result.json)
rejected incomplete receiver intervals. The series stopped after
one trial. The trace accounts for TCP payload on the wire, which
can include repeated data. A future receiver investigation needs
TCP sequence ranges and acknowledgements to distinguish duplicates
from corruption without dropping any integrity or timing check.

[Grouped drain replay](ld-series.json) passed the functional and
retry checks. The first application reply exceeded the deadline by
709559 µs, so the series failed. Do not combine runs across variants.

Replay the grouped series from the repository root with the same
environment as above. Substitute sd for ld for the sector series.

```sh
e=$PWD/docs/qualification/dec24/live-fence
FP_RUNS="$e/ld4971/guest $e/ld4972/guest $e/ld4973/guest" make qualification-check-live-migration
```

[Sector drain replay](sd-series.json) passed functional and retry
checks and failed the application deadline by 740391 µs on trial
three. Both series missed the application limit on their only run
with a completed drain wait. This correlation warrants further
measurement of busy export attempts. It does not establish the
cause or justify removing the wait. Neither series qualifies.
