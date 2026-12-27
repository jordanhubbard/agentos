# Comparing live migration storage and management inputs

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Base and tools](versions.txt)

## Why replay changed

The previous [reader](../../../../xtask/src/qualification/receiver_series/fence.rs)
looked for five source digests. The owner and custody programs both use
[fence_txn.h](../../../../tools/management/fence_txn.h) to submit ownership
transactions. Adding a different digest for that header to each of three
copies of the passing guest36 receipts still yielded a [pass](before.log.gz).
This is a deliberate receipt edit. It demonstrates missing comparison
coverage without claiming the original programs differed.

New controllers save nine source and build inputs plus the three compiled
storage tools in inputs.sha256. The controller records a SHA-256 digest of
this manifest before the remote lab and recomputes the inputs after it,
including on a deadline miss. Nested Make can rebuild the probe and local
provider. A mismatch makes that trial unusable. These checks occur outside
the timed cut. They do not change the workload, protocol or time limit.

For fresh series the reader requires complete matching manifests and
both markers bracketing the live worker record. It reports inputs_sha256
under each trial's resources. Unmarked historical captures retain their
five-file comparison. Mixing them with marked runs fails. Trusted local
records cannot detect a rewrite of all evidence, a temporary substitution
between samples or differences in unrecorded build dependencies. The
three tool digests describe files sampled on the controller's filesystem.
They do not attest which shared object a running server loaded.

## Offline regression

Run in Bash from the repository root. The unmodified copies must pass.
The second replay must reject unbound resource inputs.

```sh
p=$(mktemp -d)
cp -r docs/qualification/dec24/guest-period/b{1,2,3} "$p/"
export FENCE_PAIRS="$p/b1 $p/b1/guest $p/b2 $p/b2/guest $p/b3 $p/b3/guest"
make GUEST_OS=none qualification-check-live-fence
for i in 1 2 3; do
    printf '%064d  tools/management/fence_txn.h\n' "$i" >>"$p/b$i/inputs.sha256"
done
make GUEST_OS=none qualification-check-live-fence
```

The final [negative replay](final-negative.log.gz) exited 2 and the
[unchanged series](final-legacy.log.gz) exited 0. [Rust tests](rust.log.gz)
covered a changed digest for each added file, mixed legacy and new
inputs, omissions, missing, duplicated and reordered markers. The
xtask binary suite passed 557 tests and ignored 25. [Host](host.log.gz)
and [replica failure tests and policy](replica.log.gz) passed.

    cargo test --locked --offline -p xtask --lib --bin xtask
    make test-host
    make GUEST_OS=none policy-check test-epoch-replica

## Fresh storage-first trial

Use the [live lab setup](../live-budget/#reproduce). For the recorded
controller and guest worker, apply [the acquisition delta](acquisition.patch.gz)
to the base in versions.txt. The final patch adds reader checks and
tests. Both workers had launched before those edits. A concurrent
Rust test build delayed guest setup before the timed transfer. The
trial is evidence of input recording and a deadline miss. It cannot
attribute a timing difference to the new checks.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_FENCE_FIRST=storage
cargo xtask fetch-guest --profile buildroot.toml
timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

The [trial archive](trial.tar.gz) retains the two records, guest serial
logs and storage transcripts. Outer management command lines are omitted.
Compiler extracts retain the two root task commands. Both recorded
manifest digests matched the saved file. Management and guest workers
recorded the same executable digest. The management Make invocation
exited 2 on the callback deadline. The guest workload finished.

|Measurement|Result|
|---|---:|
|Total transfer|27,487,379 µs|
|Accepted stop request to dispatch upper bound|2,789,316 µs|
|Cut loop to relay submission|4,014,414 µs|
|Submission to application receipt|1,540,068 µs|
|Application total|5,554,482 µs|
|Maximum sampled guest clock gap|1,215,617,024 ns|

No backward samples occurred in 9,908 observations. After the final
destination revocation, write, flush, read and reconnect failed. Both
guardians reported no children and removed scratch. The following
[negative replay](repeat.log.gz) verifies the pair then deliberately
reuses its instance. Expect exit 2 with reused resource instance.

```sh
out=$(mktemp -d)
tar -xzf docs/qualification/dec26/live-inputs/trial.tar.gz -C "$out"
d="$out/trial"
FENCE_PAIRS="$d $d/guest $d $d/guest $d $d/guest" make GUEST_OS=none qualification-check-live-fence
```

One storage-first run cannot establish a passing series, network-first
behavior or performance across physical machines. Keep the five-second
limit and require three independent pairs with both withdrawal orders
via make qualification-live-fence-series.
