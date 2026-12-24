# Requester burst limit and paired trace evidence

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Pilot criteria](../../acceptance.md#requester-burst-limit-492) ·
[Verifier criteria](../../acceptance.md#paired-trace-evidence-integrity-492)

The [scheduler probes](../trace-identity/README.md) saw the requester
enter the release queue during 299 of 299 long traced batches. This
motivated reducing its maximum burst while preserving CPU share.
[Halving its period](../trace-requester/README.md) missed batch p99
twice. The [new trial](burst.patch) changes the requester alone to
500 µs per 12.5 ms. Serial and drain retain 2 ms per 50 ms.
Each participant retains 4% with unchanged authority and refill slots.
See the [root compile](flags.txt) and the [earlier experiment varying
all three participants](../trace-paired/README.md#additional-experiments).

All three uninstrumented boots used the same image, completed 100
ordered pairs, passed loss, stall and recovery checks and met the
one-second deadlines. Each missed the individual cost limits. The
second boot measured 741,131 plain and 2,330,406 traced ticks at p99.
We cannot attribute this difference solely to publication. The soak
and other host work ran concurrently. Keep default reservations.
The 30-boot qualification gate remains open.

|Serial|Measurements and digests|Individual rate loss|Individual p99 change|Batch p99 change|Combined p99 change|
|---|---|---:|---:|---:|---:|
|[1](1.txt)|[1](1.json)|8.06%|0.37%|9.45%|12.34%|
|[2](2.txt)|[2](2.json)|1.60%|214.44%|1.47%|1.48%|
|[3](3.txt)|[3](3.json)|7.50%|0.74%|24.84%|32.18%|

Use the [paired setup](../trace-paired/README.md#procedures) on
f3a5a5e35e54bd670a9e57ee74b8375d3bb61b82 in a disposable checkout.
Set PROOF to this directory. The serial extracts start at the serial
header and end after the PASS line, preserving carriage returns.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_PAIRED AOS_TRACE_BATCH
git apply "$PROOF/burst.patch"
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$i.log" 2>&1
  sha256sum _build/qemu_virt_aarch64/agentos.img
  grep ' timing {' "$i.log"
done
```

## Verifier changes

The [guest](../../../../tests/child-spawn/parent_pd.c) alternates both
loops. Odd generations execute the traced individual, plain individual,
traced batch and plain batch. Even generations invert each pair.
The traced interval from first request to drain therefore includes
one intervening control. The [reader](../../../../xtask/src/cmd_test.rs)
checks that lower bound without charging the control to tracing.
Direct, batch and combined cost formulas and thresholds are unchanged.

The [series reader](../../../../xtask/src/qualification/trace_series.rs)
now compares both ordered numeric sequences to detect repeated samples.
The file digest covers the exact bytes parsed. Host prefixes, timestamps
and whitespace can vary independently of the observations. This check
cannot authenticate a dishonest producer or detect arbitrary alterations.

On a copy of the original paired archive we set boot 1 generation 1
to 6,303,448 ticks and boot 2 generation 2 to 3,210,278 ticks, the
sum of traced samples alone. We replaced boot 4 with boot 3 plus a
different wrapper. The [old reader](pre.json) marked all 30 functional.
The [new reader](post.json) rejected exactly those three boots.
Both exited with failure because the series already missed cost limits.

All 60 original sample objects matched the archived
[paired](../trace-paired/paired.json) and [control](../trace-paired/control.json)
objects after replay. The [paired summary](paired-replay.json) and
[control summary](control-replay.json) preserve the failed cost verdicts.
For a self-contained regression from this revision run the following.

```sh
cargo test --locked --offline -p xtask trace_series
```

The tests check both lower bounds at equality and one tick below,
wrapper changes, duplicate timing and all three pilot reports. With
complete original boot directories, use AOS_TRACE_REPLAY pointing to
the applicable set of 30 logs and exit codes with make
qualification-trace-paired or make qualification-trace-series.
Expect Make exit 2 for these historical runs. Summary JSON alone
cannot reconstruct the raw logs.

During development, a source export without Git metadata failed before
replay. The rerun used a local repository. Changing whitespace in
individual timing lines triggered the existing peak-phase check first.
The duplicate test now changes batch spacing. The first report test
compared an in-memory ratio with one decoded from JSON and failed by one
floating-point step. Both reports now use identical JSON decoding and
exact comparisons, including integer ticks and verdicts.

## Regression scope

The [full xtask run](xtask.txt) passed with 412 unit tests, one ignored
and separate integration tests. [Host tests and policy checks](host.txt)
passed with make test-host policy-check. A [fresh AArch64 boot](default.txt)
at the original reservations with the revised reader passed the protocol
and direct cost checks. [Batch and combined p99](default.json) rose
42.99% and 42.94%. This used the same taskset and Make command as
the pilot with the default tree and no scheduling patch. The revision
changes host validation only. The [earlier full gate](../guest-period/selected-gate.txt)
predates this reader.
