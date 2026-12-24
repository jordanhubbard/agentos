# Direct notification and CPU replenishment

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance](../../acceptance.md#direct-signal-attribution-492)

The [ordinary Arm gate](../trace-uart/README.md#ordinary-arm-service-reservation)
spent 61,915,596 of 61,931,533 ticks in the slowest traced request's
notification interval. A signal can dispatch another thread, and
the requester may be descheduled before the syscall executes or returns.

## Direct workload

The [diagnostic](markers.patch) marks the two single requests per
generation with the existing [host observer](../trace-wait/README.md).
The marker called returned in the CSV here means immediately before
the signal on the traced side or before the final timestamp on the
plain side. The leading marker precedes the first timestamp. The final
marker follows the last timestamp. Register observation is confined
to the trusted host running the pinned AArch64 kernel on one emulated
vCPU. The marker instructions and plugin can change the timing.
These captures provide no cost qualification.

Each signal-phases row records generation, traced flag, guest ticks
through IPC return, validation and publication, then notification.
The [reader](../../../../xtask/tests/trace_wait/signal.rs) requires the
three phases to sum to the traced elapsed ticks. It verifies the
serial dispatch and reply before the boundary in both modes, 100 ordered
outcomes, the 32 rejected writes, subsequent recovery and 200 complete
windows per boot. The first request is traced in odd generations.

Guest intervals of at least 15,625,000 ticks (250 ms at 62.5 MHz)
are listed in the [report](signal.json). Times with suffix ns come
from the host observer and use the beginning of each window as origin
for dispatch timestamps. Wait arrays give the longest matched queue
residence for requester, serial and collector respectively on each
side of the marker. Waits spanning it are split there. Unmatched
queue events at a window edge cannot establish elapsed time.
Post-dispatch entries use role 1 for the requester, 2 for serial,
3 for collector and 4 for any other thread.

|Boot and events|Long plain before|Long traced before|Long signal|Peak signal ticks|Signals with collector dispatch|
|---|---:|---:|---:|---:|---:|
|[1](1.log) · [events](1.csv)|2|0|1|61,954,018|100|
|[2](2.log) · [events](2.csv)|1|0|0|18,541|100|
|[3](3.log) · [events](3.csv)|0|1|1|61,941,825|100|

All six long intervals contained a requester wait of 990–991 ms.
For example, in boot 1 sequence 72 (traced generation 36), the signal
boundary was at 57,856 ns. The requester entered the release queue at
63,818 ns and awoke at 991,000,406 ns. The collector first dispatched
after the boundary at 991,116,677 ns. The second long signal in boot 3
also contained the requester wait before the collector ran. These
observations locate the delay in the instrumented runs. They cannot
assign the same cause to every prior miss.

## More refill slots for the requester

The [second trial](refill.patch) increases only the test requester's
scheduling context by three size bits and requests the maximum extra
refills for that size. It retains 10 ms per second for the requester,
5 ms per 500 ms for the serial service and all original collector
settings, priorities and capabilities. The root task checks the new
configuration after kernel success and reports it once after sampling.
This costs eight times the storage for that one SC. It is a lab change.

### Uninstrumented direct calls

All three [same-image](refill/image.sha256) boots passed 100 pairs,
denials, deadline, exhaustion, loss and recovery. None passed direct
cost. The worst plain request took 504.07 ms and the worst traced
request took 497.21 ms. Three observations cannot establish a
scheduling guarantee. Baseline and traced p99 are guest ticks.

|Boot|Rate loss|Plain p99|Traced p99|Peak plain|Peak traced|
|---|---:|---:|---:|---:|---:|
|[1](refill/1.log)|76.48%|16,067|25,883|30,978,607|31,036,076|
|[2](refill/2.log)|77.13%|28,060|30,409,775|31,504,277|30,467,419|
|[3](refill/3.log)|78.36%|8,402|30,806,910|30,966,973|31,075,589|

Keep the production policy and the original targets. Larger refill
storage by itself did not remove the median cost of a direct signal.

### Instrumented refill comparison

The [larger-SC observations](observed/signal.json) found two intervals
of at least 250 ms. Both occurred before notification in boot 2,
generations 20 and 68, with matched requester waits of 496.16 and
496.89 ms. In both cases the first long wait preceded dispatch to
serial. The ordinary image's long notification intervals did not
recur in these captures. This does not establish a worst-case bound.
The [ordinary](image.sha256) and [larger-SC](observed/image.sha256)
observer images have different hashes. [Ordinary captures](captures.sha256)
and [larger-SC captures](observed/captures.sha256) used the same plugin.

|Boot and events|Long plain before|Long traced before|Long signal|Peak signal ticks|Signals with collector dispatch|
|---|---:|---:|---:|---:|---:|
|[1](observed/1.log) · [events](observed/1.csv)|0|0|0|62,969|100|
|[2](observed/2.log) · [events](observed/2.csv)|0|2|0|91,447|100|
|[3](observed/3.log) · [events](observed/3.csv)|0|0|0|19,561|100|

### Dispatch gaps

Across 600 traced signals the observer recorded at least one collector
dispatch in every notification interval. In 590 intervals the dispatch
roles were exactly collector, serial, collector, requester. The other
ten remain in the totals and long-interval analysis. For the exact
sequence each gap below is the median in host nanoseconds, rounded
down. The five gaps sum to the interval per sample. Medians are
computed separately.

|Configuration and boot|Exact sequences|Marker to collector|Collector to serial|Serial to collector|Collector to requester|Requester to finish|
|---|---:|---:|---:|---:|---:|---:|
|Ordinary 1|99|10,014|36,145|95,070|19,608|16,724|
|Ordinary 2|100|11,101|39,823|103,415|20,183|16,957|
|Ordinary 3|99|9,960|36,216|94,929|19,338|16,830|
|Larger SC 1|96|9,973|38,469|96,517|19,771|17,008|
|Larger SC 2|96|10,987|40,302|96,620|19,832|16,863|
|Larger SC 3|100|11,206|40,937|99,476|20,356|17,526|

The largest median gap in all six runs was between serial dispatch
and return to the collector. It includes kernel, emulator and observer
time. It does not measure UART execution alone. This identifies the
serial write and reply path as a candidate for separate measurement.

## Reproduction

Use the [lab toolchain](../../runbook.md) and the December 23
qualification lock, four-board SDK and QEMU 10.2.1 TCG. The baseline
was 0eb7ceb326. Set PROOF to this archive. For each series use a fresh
private BASELINE checkout and a new private SCHED_WORK directory.
The first and third series need the [pinned plugin header](../trace-scheduler/header.sha256)
in SCHED_WORK. The plugin runs with the host process's authority.
Restrict it to an isolated test host. The uninstrumented series and
diagnostics overlapped in part with each other and the pinned soak.
Use CPUs appropriate for the host.

Run from the current checkout with SERIES set to ordinary, refill or
observed. These select the ordinary observer, uninstrumented larger SC,
and larger-SC observer respectively.

```sh
set -eu
ulimit -c 0
unset AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_SCHED_PROBE AOS_SCHED_OUT SCHED_REFILLS
export SCHED_WORK SEL4_SDK
case "$SERIES" in
  ordinary) inputs="$PROOF/inputs.sha256" ;;
  refill) inputs="$PROOF/refill/inputs.sha256" ;;
  observed) inputs="$PROOF/observed/inputs.sha256"; export SCHED_REFILLS=1 ;;
  *) exit 2 ;;
esac
if test "$SERIES" != refill; then make qualification-trace-wait-probe; fi
(
  cd "$BASELINE"
  if test "$SERIES" != ordinary; then git apply "$PROOF/refill.patch"; fi
  if test "$SERIES" != refill; then
    git apply "$PROOF/markers.patch"
    export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
  fi
  sha256sum -c "$inputs"
  for i in 1 2 3; do
    if test "$SERIES" != refill; then export AOS_SCHED_OUT="$SCHED_WORK/$i.csv"; fi
    timeout -k 20 450 taskset -c 16-23 make test-child-spawn QEMU_TEST_TIMEOUT=300 >"$SCHED_WORK/$i.log" 2>&1
    sha256sum _build/qemu_virt_aarch64/agentos.img
  done
)
if test "$SERIES" != refill; then make qualification-trace-signal-replay; fi
cargo test --locked --offline -p xtask --test trace_wait
```

The [host and policy suite](host.txt) and [xtask tests](xtask.txt)
include the replay regression. Separate negative runs rejected duplicate
CSV and refused to overwrite an existing report. The reader checks
profile mismatch, malformed phase and timing rows, status, loss,
dispatch and marker corruption. The default target was unchanged.
The earlier [45-check gate](../trace-uart/period/gate.txt) covers the
base image only.

Capture manifests include the digest of the locally built probe. Rebuild it for capture. Replay uses the archived logs and event streams alone.
