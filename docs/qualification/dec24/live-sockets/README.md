# Combined resource and guest replay

[Issue 497](https://github.com/jordanhubbard/agentos/issues/497) ·
[Topology and prerequisites](../live-fence/README.md) ·
[Checks](../../../../xtask/src/qualification/receiver_series/fence.rs) ·
[Criteria](../../acceptance.md#coupled-resource-and-guest-replay-497)

The original guest series command accepts paths to the inner transfers.
It cannot establish which resource VMs allowed a transfer. Use the new
command for independent storage and network trials. Give it alternating
outer and inner paths, in acquisition order. Each lab prints an outer
path and retains the inner path in transfer.log. The archive below
places each inner record in a guest subdirectory. Paths must contain
no whitespace with this Make interface.

```sh
set -eu
e=$PWD/docs/qualification/dec24/live-fence
export FENCE_PAIRS=
for n in sd4971 sd4972 sd4973
do
  FENCE_PAIRS="$FENCE_PAIRS $e/$n $e/$n/guest"
done
make qualification-check-live-fence
```

Expect failure on the application deadline for this [sector series](sd-replay.json)
and for the [grouped series](ld-replay.json) with ld in place of sd.
Both series passed the functional, refusal, cleanup and retry checks.
An outer deadline failure is eligible for analysis only when it agrees
with a fresh guest replay. Every other outer failure stops replay.
The checker prints the reconstructed series before rejecting a missed
deadline. Use the exit status for acceptance.

The outer instance identifies the management deployment. A different
inner instance and cut identify the running guest. The remote-replay
event connects them. The checker reads both logs, compares the archived
transfer to a fresh replay, checks the interrupted controller sequence,
election, both seals, partial refusal, ownership, start and grants,
checks independent access counters and compares the complete disk hash.
The retained Alpha worker must be refused reads, writes and frames.
The destination still needs the local writer grant. Series must cover
both seal orders and use fresh instances. Drain runs also need a
completed observation, a changed wait and a shortened context retry.

These local records assume a trusted harness and measurement host.
They cannot attest to physical power loss, protect against fabricated
logs, prove consecutive selection or identify a mixed binary series
without the input manifests. Keep campaigns separate. The regression
test checks guest substitution, missing and reordered authority steps
and changed counters, refusals, disk and identity fields.

```sh
cargo test --locked --offline -p xtask bind_resource_and_guest_receipts
cargo test --locked --offline -p xtask report_ranges_without_accepting_ambiguous_data
```

## Relative TCP diagnostics

A missing download tail now adds an ambiguous-download event before
the relay record. The retained segment pairs are half-open byte ranges,
relative to the lowest observed data sequence. Offsets use wrapping
32-bit sequence differences with a bounded distance. ACK offsets may
be negative. The report contains no absolute sequences, client ports
or payloads. Repeated sequence space does not establish payload
equality. Internal gaps exclude unobserved leading and trailing data.
Incomplete or mixed-client observations produce a null diagnostic.
The existing exact volume, callback digest and interval gates still
decide acceptance. Older records cannot be reconstructed retroactively.

## Build consistency

The worker records five source digests in inputs.sha256 before starting
a live lab. The checker compares those fields across all supplied paths.
It accepts the original, wider manifests. The [fresh refusal trial](profile497/result.json)
used the default resource protocol and emitted [this manifest](profile497/inputs.sha256).
All five digests matched the source checkout. The check rejects the
sector and grouped mix, repeated entries, a missing build recipe and
malformed digests. Source hashes alone do not identify toolchains,
firmware or compiled binaries. These checks assume an unchanged checkout
for the duration of each build.

## Immediate TCP records

Against 23197e076a with this submission, use a disposable checkout,
the [original prerequisites](../live-fence/README.md#reproduce) and
the [socket patch](immediate.patch). Both accepted and connecting TCP
sockets must successfully set TCP_NODELAY before authentication.
The PATCH variable below points to this archive. Use a separate checkout
for each variant. Keep AOS_RESERVED_EVENTS unset for both TCP variants.

```sh
set -eu
git apply "$PATCH/immediate.patch"
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20
export AOS_FP_TARGET_SCAN=planned-parallel
cargo xtask fetch-guest --profile buildroot.toml
export AOS_LIVE_BACKOFF=drain
for order in storage network storage
do
  AOS_FENCE_FIRST=$order timeout -k 20 1050 make qualification-live-fence
done
```

Keep deadline misses for analysis and continue manually only after
confirming the sole error is the remote migration deadline. Stop at
a functional failure. The [sector replay](nd-replay.json) passed
functionally but all three replies exceeded five seconds. Repeating
the earlier [three arbiter interruptions](../live-fence/README.md#failure-injection)
with default backoff and the same socket patch again withheld
guest dispatch [before](nd497before/result.json), [during](nd497during/result.json)
and [after](nd497after/result.json) the grant sequence.
The default socket policy stays unchanged.

The sn runs additionally apply [the shorter source period](../live-fence/source.patch)
and set AOS_FP_SOURCE_PERIOD=live-block for the timed trials. Use
the same source patch for replay. The first two had no drain wait
but still missed the application limit. The second took 4.842 s
through dispatch alone. Delayed acknowledgement and drain time cannot
by themselves account for all misses.

## Durable event placement

[Append test](append.c) measured 128 new 256-byte records per
round. Every record opens, writes, synchronizes and closes the file.
The test reads every byte back and removes its own temporary file.
Run it in a private directory on each filesystem in parallel.

```sh
cc -std=c11 -O2 -Wall -Wextra -Werror "$PATCH/append.c" -o "$WORK/append"
(cd "$PRIMARY" && "$WORK/append") &
primary=$!
(cd "$SECOND" && "$WORK/append")
wait "$primary"
```

The first probe ([primary](primary.jsonl), [second](second.jsonl))
ran the first four rounds only. O_DSYNC provided no consistent
advantage over fdatasync on append. A second invocation included
two fixed-offset rounds, initializing and syncing the entire file
before starting the clock. With these overwrites, median latency
measured about [3 ms on nvme0n1p2](primary-fixed.jsonl) and
[1 ms on nvme1n1p2](second-fixed.jsonl), both ext4. Background
load was variable. The probe measures system call completion and
readback. It does not test persistence through power loss.

Only the dedicated live guest transfer process can opt into the
[reserved event file](../../../../xtask/src/qualification/reserved_events.rs).
Set AOS_RESERVED_EVENTS=1 with the sector profile and drain backoff.
Omit both patches and leave AOS_FP_SOURCE_PERIOD unset. Run once
per order with the source checkout and build tree on the chosen
drive. The res campaign used the primary. The sec campaign used the
second drive. Both left TMPDIR on the primary, so this compares
checkout and evidence placement, not migration to a separate storage
server.

Initialization exclusively creates a 256 KiB file, writes space
padding and a final newline, and syncs both file and directory.
A process-local mutex sequences writers. Each complete event,
including the preceding newline for subsequent records, uses one
positional write followed by fdatasync. Previously accepted records
are untouched. At a successful boundary the remaining spaces belong
to the final JSON line. A short write can leave a malformed final
record. That failure, capacity exhaustion and sync errors disable
further writes and fail the run. There is no restart or truncation
of the journal. Never use the mode with independent writer processes.
The ordinary append path remains the default.

## Regressions and interpretation

The [host summary](host.txt) covers `cargo test --locked --offline -p xtask`
and `make test-host policy-check` with the [pre-driver inputs](host-inputs.sha256).
An earlier formatting check failed on the new missing-interval branch.
After formatting, the locked main unit run passed 404 tests with one
ignored. The [negative command checks](rejections.txt) used a mixed
sector/grouped manifest, transposed guest inputs, a duplicated deployment
and an unmatched path. The last line is the unchanged guest-only checker
rejecting the original sector deadline.

The [shorter source replay](sn-replay.json) failed retry coverage
and all three deadlines. The third scratch build compiled the new
manifest helper functions before its caller was overlaid, emitting
five unused-code warnings. All three replayed together under the
final checker with the source patch. The immediate-write experiments
preceded in-process manifest recording. Their wider manifests were
captured from the build overlay. The new [normal protocol observation](profile497/inputs.sha256)
and reserved-file runs use the in-process manifest.

## Run three transfers automatically

Use a private local checkout on Linux with the [dual-lab prerequisites](../live-fence/README.md#reproduce)
and no experimental patches. Start without fault injection. The command
below matches the independent automated run. Leave AOS_RESERVED_EVENTS
unset to use the default append path.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20
export AOS_FP_TARGET_SCAN=planned-parallel AOS_LIVE_BACKOFF=drain
export AOS_RESERVED_EVENTS=1
cargo xtask fetch-guest --profile buildroot.toml
make qualification-live-fence-series
```

The top-level guardian runs three individual guarded scenarios, storage
first, then network first, then storage first. It allows up to 1050
seconds per trial, 90 seconds for replay and 3300 seconds overall.
Each transfer-N.log names its outer directory. Its transfer.log names
the guest directory. The campaign verifies the expected directory type,
the guest transcript, both resource services, first seal and deployment
uniqueness before moving on. Only an exit consistent with successful
verification or a confirmed deadline miss permits the next trial.
The pairs are recorded in events.jsonl. Check result.json for the
verdict and replay.log for any completed aggregate. Incomplete campaigns
can have no replay.log. A successful first transfer alone cannot pass.

[Automated campaign inputs](campaign-inputs.sha256) include the new
driver. [First campaign host checks](campaign-host.txt) passed with 405 unit
tests in the main locked target, one ignored and a second copy of the
unit tests through make test-host. Count each test once. The
[standard gate](gate.txt) passed all 45 emulator checks, with
[these earlier host inputs](gate-inputs.sha256) before addition of
the manifest recording, event reservation and automated campaign.
It uses the ordinary boot profiles. It provides no live timing evidence.
The [command failures](rejections.txt) separately test the paired
evidence interface.

## Timed outcomes

[Primary campaign](res-replay.json) and [second campaign](sec-replay.json)
both met the retry and functional requirements. Both missed the
deadline. The primary had two misses. The second had one. An earlier
invocation of the primary replay in the automated campaign checkout
was stopped after Cargo build lock contention during its second build.
Replay completed in the separate standard-gate checkout. Use different
checkouts for concurrent measurements. The workload, builds and
independent soak shared a physical host throughout. These observations
cannot isolate the hardware effect of drive choice.

Times are microseconds. Stop is the upper bound through dispatch.
Application includes rejected attempts. Drain is only time spent
polling for a new generation. Every listed transfer advanced all
4096 pages, recorded zero backward guest-clock samples and matched
the complete remote volume. Only consecutive cases within a single
series count toward acceptance.

|Trial|Transfer|Stop|Application|Attempts|Drain|Deadlines|
|---|---:|---:|---:|---:|---:|---|
|[nd4971](nd4971/transfer.json)|28723739|2788840|5798546|4|1212333|Miss|
|[nd4972](nd4972/transfer.json)|30067993|3574526|5137689|4|219836|Miss|
|[nd4973](nd4973/transfer.json)|31584022|3845871|6740984|3|1237292|Miss|
|[sn4971](sn4971/transfer.json)|23455733|4284994|5452367|1|0|Miss|
|[sn4972](sn4972/transfer.json)|22684610|4841993|5872924|1|0|Miss|
|[sn4973](sn4973/transfer.json)|24319070|3643405|5462728|2|0|Miss|
|[res4971](res4971/transfer.json)|27813248|2720231|4939735|3|953192|Pass|
|[res4972](res4972/transfer.json)|31336884|2967140|6022704|5|926156|Miss|
|[res4973](res4973/transfer.json)|28250839|3027374|6747698|7|833173|Miss|
|[sec4971](sec4971/transfer.json)|29633754|2759007|5276540|4|984120|Miss|
|[sec4972](sec4972/transfer.json)|26990485|2682006|4865836|2|854712|Pass|
|[sec4973](sec4973/transfer.json)|29666546|2793296|4212322|2|0|Pass|
|[auto4971](auto4971/transfer.json)|33540645|3247545|4921443|4|0|Pass|
|[auto4972](auto4972/transfer.json)|30943553|3044226|5330736|4|960070|Miss|
|[auto4973](auto4973/transfer.json)|34641372|2962773|6728921|8|935911|Miss|

## Initial driver failure

The first automatic series verified all three guest and service pairs.
The [campaign events](driver-first.jsonl) show that the runner tried
to start its aggregate checker from a deleted executable path. A
concurrent Cargo invocation from this checkout rebuilt dependencies
during transfer two. The original executable can continue running
after replacement, but its old path cannot launch another process.
The [driver failed](driver-first.json) and cleaned up. An independent
[replay](auto-replay.json) confirmed full functional and retry coverage
and two deadline misses. Trial three needed seven retries. The last
three waiting periods were 137, 274 and 411 ms.

The Linux worker now executes /proc/self/exe directly for the final
checker, which pins the running program instead of resolving a
replaceable filename. The regression test starts a private hard link,
removes the temporary link after launch and requires the running child to execute
its own test listing successfully. Parent and child both passed.

```sh
cargo test --locked --offline -p xtask replay_after_executable_replacement
```

A first regression fixture used a newly copied executable. It passed
in isolation but hit ETXTBSY during [host integration](busyhost-failure.txt)
and the [first gate retry](gateagain-failure.txt). A private hard link
avoids opening an executable for writing. Only that link is removed.
The [new host run](final-host.txt) passed including both executions
of the 406-test pass set and one ignored unit. The
[campaign rebuild](rerun-inputs.sha256) and [final inputs](final-inputs.sha256)
differ only in the test fixture in fence.rs.

## Corrected driver result

The [second campaign](driver-final.jsonl) reached [aggregate replay](driver-replay.json).
The [guardian](driver-final.json) recorded the failure and zero remaining
children. The standalone checker on the archived directories produced
byte-identical JSON and the same application deadline rejection.
The first two transfers passed. The last missed by 242094 µs.

|Trial|Transfer µs|Stop µs|Application µs|Attempts|Drain µs|Deadlines|
|---|---:|---:|---:|---:|---:|---|
|[again4971](again4971/transfer.json)|31645826|2463091|4909618|4|993438|Pass|
|[again4972](again4972/transfer.json)|28327658|2475514|3985988|3|26737|Pass|
|[again4973](again4973/transfer.json)|28000139|2421986|5242094|6|983359|Miss|

The [last run](again4973/guest/events.jsonl) waited 983359 µs on
the drain and scheduled additional context waits of 23, 46, 69 and
137 ms. Dispatch through the HTTP reply includes the 1417681 µs
from submission to callback. The [independent resource interval](again4973/events.jsonl)
of 207890 µs overlaps the move. Do not add it to the stop time.
The services rejected 124 stale reads, 124 stale writes and 124 stale
frames. The final disk matched and all tracked pages advanced.
All three transfers preserved the guest state checked under these
conditions. The series failed the repeatability requirement. Changing the
TCP option, placement or event file alone cannot establish the
five-second guarantee.

For the independent comparison use the second campaign directories.

```sh
e=$PWD/docs/qualification/dec24/live-sockets
export FENCE_PAIRS=
for n in again4971 again4972 again4973
do
  FENCE_PAIRS="$FENCE_PAIRS $e/$n $e/$n/guest"
done
make qualification-check-live-fence
```

## Final regressions and interrupted release

The [final gate](final-gate.txt) on the [final overlay](final-inputs.sha256)
passed 25 Arm, 10 x86-64 and 10 RISC-V checks. The negative trials
below used that overlay, drain backoff and the reserved file, without
the experimental socket or source patches.

|Arbiter failure|Owner|Active remote services|Guest release|
|---|---|---|---|
|[Before ownership commit](again497before/events.jsonl)|Alpha|Neither|Blocked|
|[After commit, before start](again497during/events.jsonl)|Beta|Neither|Blocked|
|[After both grants](again497after/events.jsonl)|Beta|Both for Beta|Blocked|

In each case the inner transfer failed at the explicit abort guard.
The outer result required that refusal and complete cleanup. The
[independent check](interruption-check.txt) repeated the original
ownership assertions and negative controls against these archived
trials. To reproduce in a disposable checkout, use the [original
interruption commands](../live-fence/README.md#failure-injection)
with AOS_LIVE_BACKOFF=drain and AOS_RESERVED_EVENTS=1 exported.
For the archive check change only the fixture paths in a temporary
copy of the existing Rust integration test.

```sh
sed -e 's@dec24/live-fence@dec24/live-sockets@' -e 's/interrupt497/again497/' \
  xtask/tests/live_fence.rs >xtask/tests/current_ownership.rs
cargo test --locked --offline -p xtask --test current_ownership independent_owner_start_and_grants
```

These trials cover a single Linux test host with separate QEMU
machines. They do not test physical fencing, recovery after host loss,
cross-ISA relocation or other guests. The ambiguous-download diagnostic
has component coverage. No new ambiguous TCP interval occurred in the
completed timed campaigns.
