# Local Arm live migration callback

[Issue 511](https://github.com/jordanhubbard/agentos/issues/511) ·
[Criteria recorded before each configuration](criteria.txt) ·
[Earlier misses](../dispatch-rewrite/README.md#ordinary-transfers)

The private Buildroot pair runs on Arm virt under QEMU TCG with a
local NBD provider and private etcd voters. Both boards share one
Linux host. This measures an application callback from cut-loop entry,
including retries and activation. The final stop interval bounds time
from the last suspension to dispatch. The largest gap between visible
disk records is a third measure. None establishes uninterrupted execution.

The [worker](../../../../xtask/src/qualification/mod.rs) can now
reserve its 256 KiB journal for a local guest36 transfer. Each record
still requires a complete write and data sync. The [series check](../../../../xtask/src/qualification/receiver_series.rs)
checks the marker, position and file size and refuses mixed modes.
[Replay tests](../../../../xtask/tests/live_migration.rs) cover a short
reservation and a series mixing reserved and ordinary records.

[reserved1](reserved1/result.json) changed journal allocation alone
from the previous guest36 profile. Dispatch took 4.289 s and the
application responded after 5.542148 s. The source IRQ observation to
suspended state alone took about 0.53 s. [held1](held1/result.json)
also used drain polling, a held source write and 1 ms every 100 ms for
each of three source block services. This keeps the original 1% per
service. Dispatch took 4.005 s and callback took 5.003579 s. Both
transfers passed functional checks and failed the application deadline.
These trials do not isolate the effect of each change.

## Reproduce

Use the [private receiver setup](../live-cold/README.md#reproduce)
on local storage. Clear other AOS overrides. The [original host](original-host.gz) and
[original transfer](original-source.gz) source lists match. These Git blob IDs identify
tested inputs because the private copy has an older Git index.
[reserved1](reserved1-source.gz) predates local live-100 selection.
Cargo.lock SHA-256 was
`3e72225020bd2fd120cff60c33346c06235f991ad26fd3b64d497c6f00e05bb9`.

The original affinity included two high-frequency cores with both
siblings and eight slower cores. The next series uses one logical CPU
on each of eight high-frequency cores on the same i9-14900KF. See
[host topology](cpus.txt). Affinity restricts eligible CPUs without
granting exclusive use. Keep the guest CPU reservations unchanged.

```bash
set -eu
export TMPDIR=/var/tmp AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
timeout -k 15 600 taskset -c 12-23 make qualification-live-migration
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
timeout -k 15 600 taskset -c 12-23 make qualification-live-migration
for i in 1 2 3; do
    timeout -k 15 600 taskset -c 0,2,4,6,8,10,12,14 make qualification-live-migration
done
```

Use the three fresh Qualification evidence directories as FP_RUNS.
For retained replay in a clean shell use the commands below.

```bash
d="$PWD/docs/qualification/dec24/callback511"
FP_RUNS="$d/perf1 $d/perf2 $d/perf3" make qualification-check-live-migration
make test-host
cargo test --locked --offline -p xtask
```

## Consecutive series

The [unsampled series](perf.check) failed on perf1. The [sampled
series](cpu.check) failed on cpu3. Each completed three held-write
drains. For cpu1 through cpu3, repeat the perf commands with
`AOS_RECEIVER_CPU=1` exported. For four1 through four3 also replace
the taskset mask with `4,6,8,10`. Replay each group separately by
substituting its three directories in FP_RUNS. The raw CPU observations
come from Linux schedstat for the QEMU receiver vCPU thread. Its mask
was sampled at startup. Each counter window brackets the actual relay
timestamps and can include work immediately outside them.

In cpu3 the final guest FIN to callback SYN lasted 1.290060 s. The
bracketing CPU samples recorded 542 ms running and 15.7 ms on the host
run queue. The observer cannot attribute the remaining time to
individual guest threads. The same series contains two callbacks below
four seconds. The passing series under a different mask still
leaves a timing risk under host contention.

|Run|Dispatch ms|Application µs|Final stop upper bound µs|Live transfer µs|Disk gap ms|
|---|---:|---:|---:|---:|---:|
|[perf1](perf1/result.json)|3521|5252757|2674101|26249018|6014|
|[perf2](perf2/result.json)|3348|3898492|2401227|20402329|4201|
|[perf3](perf3/result.json)|3331|3918622|2273569|20137991|4241|
|[cpu1](cpu1/result.json)|3271|3984277|2416794|19614391|3684|
|[cpu2](cpu2/result.json)|3204|3859243|2250220|19558518|4217|
|[cpu3](cpu3/result.json)|4439|6266036|3252762|25084551|6913|
|[four1](four1/result.json)|3466|4348763|2609203|22423781|4109|
|[four2](four2/result.json)|3944|5651771|3184473|26719017|7943|
|[four3](four3/result.json)|3277|3885549|2351300|19150888|3691|
|[local1](local1/result.json)|2480|3208359|2479902|18360476|3995|
|[local2](local2/result.json)|2547|4061456|2547765|21108931|4132|
|[local3](local3/result.json)|2521|3365966|2521524|20840573|4098|
|[local4](local4/result.json)|2363|3209082|2363150|21024081|3761|
|[local5](local5/result.json)|3015|4077734|3012402|20949032|4623|
|[local6](local6/result.json)|2444|3732471|2444152|21580366|4182|

[four](four.check) failed on four2. For [local](local6.check) run
reserved1 six times with the eight-core mask and AOS_RECEIVER_CPU=1.
Use all six retained directories in order. This keeps the ordinary
one-second writer, default source periods and context retry policy.
The verifier refused the first [three](local.check), [four](local4.check),
[five](local5.check) and [six](local6.check) trials. All met timing but
none exercised a shortened retry. These are overlapping replays of
the same six transfers.

## Rejected experiment with increased write frequency

Apply [the experimental patch](burst.patch) using git apply in a disposable checkout. The patched guest writer
still syncs every 512-byte record before recording its uptime and has
64 available sectors. It requests a half-second sleep for the first
32 records, then one second to avoid exhausting the bounded log
during the post-migration tests. This adds write pressure during
pre-copy and reduces the expected time waiting to inject a busy write.
The controller starts timing before waiting for the write. The elapsed
times include all refusals, resumes and drain polling. Require a
sub-second pair of recorded source writes, a verified held write,
the full disk comparison, an unchanged guest worker and clock, retained
network flow, source fence, version-one grants and IPC pressure.

```bash
export TMPDIR=/var/tmp AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
export AOS_RECEIVER_CPU=1 AOS_LIVE_WRITE_BURST=1
for i in 1 2 3; do
    timeout -k 15 600 taskset -c 0,2,4,6,8,10,12,14 make qualification-live-migration
done
d="$PWD/docs/qualification/dec24/callback511"
FP_RUNS="$d/burst1 $d/burst2 $d/burst3" make qualification-check-live-migration
```

The experiment [missed](burst1/result.json) at 5.465027 s with 56
acknowledged records. [burst2](burst2/result.json) reached 4.630213 s
but consumed 63 of 64 available sectors. [burst3](burst3/result.json)
logged a callback near 6.35 s, then the console command failed to
return the probe-stopped marker. No completed RAM receipt was
available to the [series check](burst.check). The guardian reaped the
worker and removed scratch. The workload change is excluded from the
current tree. [Source list for this experiment](burst-source.gz).

## Full P-core affinity mask

Use the original one-second writer in an unpatched checkout. Run the
same commands as the sampled eight-core series with the host taskset
mask 0-15. This permits both siblings on each of the eight P cores.
Leave AOS_LIVE_WRITE_BURST unset. The [source list](source.gz)
differs from the previous original only in offline tests.

The [three-run replay](smt.check) passed. Each transfer recorded a
completed drain, continued the existing download over the retained
HTTP connection, verified ownership transitions and a distinct cut.
The maximum observed gap between disk records exceeded five seconds.
The five-second bound applies to the callback and the final-stop
estimate. The live transfer bound is 60 seconds. These results
qualify this specific local profile only. Earlier misses remain evidence
of timing variability. No causal benefit of SMT, guarantee under
arbitrary load or physical-host migration follows from three passes.

|Run|Dispatch ms|Application µs|Final stop upper bound µs|Live transfer µs|Disk gap ms|
|---|---:|---:|---:|---:|---:|
|[smt1](smt1/result.json)|3602|4082175|2409444|20667112|4121|
|[smt2](smt2/result.json)|3693|4758919|2829301|24018731|5476|
|[smt3](smt3/result.json)|3230|4430549|2712088|23717478|5216|

All 4096 monitored pages advanced in each run. The guest clock
reported zero backward steps and a maximum sample gap of 1.214 s
across the three transfers. The trusted observer and controller
share a host. TCP continuity here concerns the existing download.
The callback is a separate HTTP request. See the supporting archives
for build logs, transaction inputs and outputs, stderr and consoles.
The [offline regression tests](../../../../xtask/tests/live_migration.rs)
replay the passing and rejected groups independently.

To reproduce the passing configuration from a clean environment run

```bash
export TMPDIR=/var/tmp AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
export AOS_RECEIVER_CPU=1
for i in 1 2 3; do
    timeout -k 15 600 taskset -c 0-15 make qualification-live-migration
done
```

To verify the retained series run

```bash
d="$PWD/docs/qualification/dec24/callback511"
FP_RUNS="$d/smt1 $d/smt2 $d/smt3" make qualification-check-live-migration
```

[make test-host](host.log.gz) passed. The [xtask suite](xtask.log.gz)
passed 512 tests with ten ignored on the [final test tree](host.gz).
All 23 guardians recorded zero remaining children and removed scratch.
