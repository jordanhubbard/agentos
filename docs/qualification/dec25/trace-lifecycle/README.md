# Timing a complete pressure cycle

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Delivery replay](delivery.json.gz)

## What an ordinary boot already proves

The host reader adds cycle_floor to the per-boot ticks in delivery.json
without changing guest code, sampling or acceptance. Each generation
runs two individual calls and two 64-call batches. The one-second trace
deadline starts at the traced individual call and ends when the producer
observes consumption. It includes one interposed plain segment.

|Generation|Call order|Minimum cycle duration|
|---|---|---|
|Odd|Traced direct, plain direct, traced batch, plain batch|Drain plus plain batch|
|Even|Plain direct, traced direct, plain batch, traced batch|Plain direct plus drain|

Adding all four segments to drain would double count work. The bound
excludes any gap between the outside segment and the drain interval.
It also leaves out lifecycle setup and teardown. The report preserves
all 100 lower bounds in generation order, their sum, maximum and p99
(second largest, earliest generation first on ties). Units are guest
ticks at 62.5 MHz. A missing complete boot has null ticks.

Replaying the [prior 30 boots](../trace-intervals/series) reproduced
the six deadline failures and seven all-cost passes. Among 2400 complete
generations, two lower bounds exceed one second. Both occur in boot 17.

|Generation|Drain ticks|Plain batch ticks|Lower bound in seconds|
|---|---:|---:|---:|
|19|24,929,203|43,469,740|1.0944|
|35|37,732,124|49,665,209|1.3984|

The traced work met its deadline in both cases. These results rule out
extending that claim to a whole pool-exhaustion and revocation cycle.
Shorter bounds cannot prove a cycle finishes within a second. The
[comparison](regression.txt) found no change to existing timing fields.

## Scheduling experiment

On 4c77a794 apply now.patch.gz or yield.patch.gz separately in disposable
trees. The parent reads CNTPCT_EL0 before run_generation, after
the 61st allocation fails, immediately around the optional seL4_Yield
using that previous read as the start, after peer_probe and on return
from run_generation. The resulting four intervals are setup, admission,
probe and teardown. The probe includes opening and negative tests on
generation 1 and stall recovery on generation 100. No changes to either
arm of the paired comparison. Admission applies once to both arms.
A Yield has a cost and cannot guarantee a full replenishment.

After all 100 generations the private image prints one lab marker and
one cycle-ticks row per generation. Each row carries the generation
and four successive differences. The diagnostic reader requires that
the probe covers the minimum above. It checks fixed pressure, authority,
ordinary scheduling and original metrics. The qualification reader
rejects these experiments even if the lab marker is removed. Additional
clock reads, storage and code layout may themselves change timing.

Run now-1, yield-1, yield-2, now-2, now-3, yield-3 on a shared Linux
i9-14900KF, QEMU 10.2.1 TCG, Arm virt with one Cortex-A57, Microkit
2.3.1-agentos-e60776ac-cr2. Set P to the absolute evidence directory
and MODE to now or yield. Start from the base for each build.

```sh
gzip -dc "$P/$MODE.patch.gz" | patch -p1
timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

## Validation commands

On this revision the following commands independently check the captures
and regenerate the archived series. The final command should fail with
an incomplete functional series. Use a fresh replay directory.

```sh
cargo test --locked --offline -p xtask --lib trace_series::delivery -- --nocapture
cargo test --locked --offline -p xtask
make test-host
p=docs/qualification/dec25/trace-intervals/series
export AOS_TRACE_REPLAY=$(mktemp -d)
for i in $(seq 1 30); do
    gzip -dc "$p/$i.log.gz" >"$AOS_TRACE_REPLAY/$i.log"
    cp "$p/$i.rc" "$AOS_TRACE_REPLAY/"
done
make qualification-trace-paired
```

## Observations

The first generation of now-2 spent 3,033,119 ticks (48.53 ms)
between consecutive counter reads with no explicit Yield. The first
yield boot missed direct p99 at generation 15. Of 1,240,628 ticks,
1,222,191 elapsed after STATUS returned. Neither timestamp identifies
which thread or host activity intervened. These times can include
off-CPU waits. They do not establish CPU consumption.

The following rows show direct, batch and combined results in order.
Each triple gives median rate loss (%), p99 increase (%) and whether
both limits passed (strictly below 5% and 10%). Negative means better.

```text
now-1 [-52.75,-48.16,true] [0.91,-16.61,true] [0.72,-17.04,true]
now-2 [8.2,-9.08,false] [1.63,23.96,false] [1.68,23.88,false]
now-3 [4.43,-41.04,true] [1.45,-14.21,true] [1.04,-14.29,true]
yield-1 [6.6,583.28,false] [4.52,3.31,true] [4.61,3.36,true]
yield-2 [3.66,25.31,false] [-3.02,0.63,true] [-2.6,-16.34,true]
yield-3 [7.18,-1.9,false] [18.47,-1.27,false] [7.74,-0.65,false]
```

Times in guest seconds rounded to four places. Setup, admission, probe,
teardown and total sum 100 cycles. The final column is the p99 duration
of one complete cycle. The per-cycle minimum is checked against the
probe alone. See [replay output](lifecycle.log.gz) for exact ticks.

|Boot|Setup|Admission|Probe|Teardown|Total|p99|
|---|---:|---:|---:|---:|---:|---:|
|now-1|13.2783|0.0001|12.2|1.9635|27.4419|0.7318|
|now-2|12.5597|0.0487|11.7781|1.7917|26.1783|0.6013|
|now-3|19.3887|0.0002|16.3014|2.8479|38.5382|0.8007|
|yield-1|15.0456|0.6693|13.9518|1.9579|31.6245|0.7977|
|yield-2|12.2227|1.2742|11.4326|1.5467|26.4762|0.6482|
|yield-3|20.6135|0.7979|21.1692|2.8964|45.4769|0.7958|

All six boots completed. The yield variant missed direct cost in all
three, and its total lifecycle time was higher in each matched round.
Immediate dispatch met all costs twice. All 600 probe durations covered
the derived minimum. Keep immediate dispatch. Neither image qualifies.
The host suites passed (571 xtask tests, 15 ignored, and make test-host).
No production system image change or new full OS gate claim.
