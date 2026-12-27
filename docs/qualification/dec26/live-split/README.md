# Management CPU placement during a remote transfer

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Host cores](cpus.txt) · [Run records](checks.txt)

Two storage-first pilots used the same executable and the same
[launcher patch](placement.patch.gz) on 9ee23eba. Both ran the
nested migration on logical CPUs 0–15. These share eight physical
cores. The first pilot placed the outer controller, remote quorum
and KVM management VMs on CPUs 16–31, a separate set of sixteen
lower-frequency cores. The second pilot placed both groups on 0–15.
Neither set was exclusive. The nested transfer includes its local
quorum and a QEMU socket relay without a machine.

The [separate](separate.txt) and [shared](shared.txt) samples record
process ID, command name, allowed CPU list and executable basename after
the two ARM processes appeared. The controller failure tests had
already stopped two management VMs. The [first](separate-threads.txt)
and [second](shared-threads.txt) thread samples cover both ARM boards.
These are snapshots from /proc, with no claim of continuous isolation.

## Reproduce

Use the [quarantine lab prerequisites](../quarantine/#reproduction)
in a disposable checkout at 9ee23eba on a host with this topology.
Set PATCH to the absolute path of placement.patch.gz from this study.
Start without other AOS overrides. Run the trials sequentially.

```sh
gzip -dc "$PATCH" | git apply -
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_FENCE_FIRST=storage
cargo xtask fetch-guest --profile buildroot.toml
tools=$(mktemp -d)
timeout -k 20 1050 taskset -c 16-31 make qualification-live-fence BUILD_TMP_DIR="$tools"
timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$tools"
```

The [archive](receipts.tar.gz) retains both pairs, omitting remote
administrative commands. The compiler extracts contain the root task
commands. Absolute build paths are identifiers only. In a fresh shell
at the evidence revision, replay both pairs and deliberately repeat the
first. Expect duplicate instance rejection after both pairs validate.
This does not satisfy the three-transfer series requirement.

```sh
out=$(mktemp -d)
tar -xzf docs/qualification/dec26/live-split/receipts.tar.gz -C "$out"
a="$out/proof/separate"
b="$out/proof/shared"
FENCE_PAIRS="$a $a/guest $b $b/guest $a $a/guest" make GUEST_OS=none qualification-check-live-fence
```

## Results

Both guest workers resumed, completed atomic readback and replayed
ownership. Each trial recorded one busy write refusal, a ready decision
and terminal writer denials. No backward guest clock samples were
observed. The management and guest guardians reported zero remaining
children and removed scratch. Both outer Make calls exited 2 because
the callback missed the strict five-second deadline.

|Metric|Separate|Shared|
|---|---:|---:|
|Stop attempts|3|6|
|Dispatch (ms)|4429|4764|
|Final stop through dispatch upper bound (µs)|2670919|3142039|
|Remote cut to ready (µs)|2190927|2450071|
|Submission to callback (µs)|2086243|2053948|
|FIN to SYN (µs)|1277880|1228476|
|Application (µs)|6517892|6819210|
|Transfer (µs)|30501480|31229854|
|Maximum guest clock sample gap (ns)|3595730192|1315839952|
|Maximum disk record gap (ns)|4879926458|5707197871|

The first callback arrived 301318 µs sooner. Stop attempts differed,
the post-submission interval actually grew by 32295 µs, and the first
run had the larger clock gap. One sample per placement with different
retry counts on a shared host cannot establish a performance benefit.
Keep the default launcher. No physical or live qualification follows.
