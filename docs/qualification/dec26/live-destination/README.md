# Destination storage checks at shutdown

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Results](checks.txt) ·
[Source checks](../live-source50/) · [Lab setup](../live-budget/#reproduce)

## Evidence gap

The passing guest36 b1–b3 series still passed after four independent
alterations to b1. The reader accepted a successful write appended after
the fence, a deleted QEMU denial, one write attributed to another PID
and a revocation count of 54 in place of 55. All four now fail before
a series report is emitted. These are deliberately edited test records.
We did not observe a guest bypassing revocation.

The [controller](../../../../xtask/src/qualification/handoff/checkpoint/volume/epoch/destination.rs)
already checked the final journal and disk before grant rotation.
It now retains that provider transcript and predicts the exact remaining
records from the retained client's PID and the VM's PID. After the
provider exits, require byte equality. An already reaped receiver
has only the retained-client probe. A receiver that actually ran must
also show the denied 4096-byte QEMU write after the 512-byte denial.

New live transfers with a deliberately held source write record the
expected destination log digest and probe identity. The
[reader](../../../../xtask/src/qualification/receiver_series.rs) rechecks
the digest, early denial, readback probes, sole writer, resumed journal
position, sector coverage, write count and terminal denials. Older held
archives with the log get the structural checks. Archives without
either the digest or the log retain their historical coverage. Replay
rejects mixing the two generations of receipts. The controller and
archive storage remain trusted. The digest cannot prevent coordinated
forgery of evidence.

## Observations

The [storage-first transfer](transfer.json) ran on one Linux host with
seven management VMs and two ARM QEMU boards. The destination journal
advanced from 12 to 48 records. The provider logged 69 successful
writes including other disk traffic. The final file matched the receipt.
The guest clock reported zero backward samples and a maximum gap of
1.198 seconds. The largest disk record gap was 5.589 seconds.

|Measurement|Observed seconds|Exclusive limit|Result|
|---|---:|---:|---|
|Transfer|28.582730|60|Pass|
|Final stop through dispatch upper bound|2.715040|5|Pass|
|Cut loop to application reply|6.424676|5|Fail|

The controller exited with a deadline error and Make returned 2.
This single run provides no series qualification. A separate
[grant rewrite](grant/events.jsonl) stopped a paused receiver before
dispatch. Its [provider](grant/provider-destination.log) recorded zero
successful writes. The journal stayed at 14 records. The
[retained connection](grant/destination-retained.log) lost access and
[cleanup](grant/result.json) left no children. Make returned 0.

## Reproduction

Use the [control environment](../live-budget/#reproduce) and private
Linux scratch. For the exact acquisition build apply
[the experiment](experiment.patch.gz) to e78f4684. The final revision
adds the regression test and context for a missing file. Clear other
AOS overrides before these commands. Run the fault case separately
even when the timed run fails.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
cargo xtask fetch-guest --profile buildroot.toml
AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1 AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence
AOS_LIVE_PERIOD=seven-net20 AOS_LIVE_FAULT=grant-rewrite timeout -k 15 600 taskset -c 12-23 make qualification-live-migration
```

The [archive](receiver.tar.gz) contains both provider histories, the
guest event reservation, CPU samples, serial streams, clock probes
and management results with management command records omitted.
Use disposable copies. The deliberate duplicate below must fail with
`reused resource instance` after the first pair validates. Removing
the destination log from the copy must instead fail on missing evidence.

```sh
out=$(mktemp -d)
tar -xzf docs/qualification/dec26/live-destination/receiver.tar.gz -C "$out"
d="$out/proof/receiver"
FENCE_PAIRS="$d $d/guest $d $d/guest $d $d/guest" make GUEST_OS=none qualification-check-live-fence
mv "$d/guest/provider-destination.log" "$out/saved"
FENCE_PAIRS="$d $d/guest $d $d/guest $d $d/guest" make GUEST_OS=none qualification-check-live-fence
make GUEST_OS=none qualification-check-live-net36
cargo test --locked --offline -p xtask
make test-host policy-check
```

On the final revision 605 Rust tests passed and 33 were ignored.
Guest36 replay and host and policy checks passed. No physical hardware
or new OS build gate was used for this host checker change.
