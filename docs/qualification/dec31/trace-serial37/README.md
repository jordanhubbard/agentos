# Serial replenishment every 37 ms with a 100 ms requester

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Lab](base) · [Reader parent](reader) ·
[Host and toolchain](versions) · [Raw logs](paired/)

The [four-call trial](../trace-four/) often exceeded the combined p99
limit in the batch alone. The [97 ms trial](../trace-offset/) used a
short requester. Here the requester retains the larger burst used in
the [asymmetric trial](../trace-asymmetric/). The serial service period
no longer divides the requester period evenly. The experiment asks if
this reduces tail latency across repeated boots. The [private patch](trial.patch.gz)
changes burst and period together to maintain the 4% reservation.
Neither the ratio nor guest timing reveals actual refill phase.

| Arm | Requester µs | Serial µs | Collector µs |
|---|---|---|---|
| stock | 2000/50000 | 2000/50000 | 2000/50000 |
| asym | 4000/100000 | 1000/25000 | 2000/50000 |
| serial37 | 4000/100000 | 1480/37000 | 2000/50000 |

All three use one Arm virt TCG vCPU, release seL4 MCS, 56 extra
refills per role, zero flags and priorities 150/225/235. Guest counter
ticks (62.5 MHz) include host delays. CPU affinity did not reserve
cores. Host regression work overlapped parts of the run on other CPUs.

The [reader](../../../../xtask/src/qualification/trace_serial37.rs)
checks the rotation, built image receipts and identical requester and
collector ELF hashes in all timed builds and the restoration. It checks
loader and image identity in the transcripts, including the separate
RX build. It reserves previous timing samples before measuring the new
controls. Each boot has 100 generations with alternating arm order
under pressure, one direct STATUS and 64 batch decisions per arm.
The [production reader](../../../../xtask/src/qualification/trace_series.rs)
excludes private schedule and RX images even with rewritten markers.

## Reproduction

Follow the [private lab setup](../trace-asymmetric/#reproduction).
Use the lab at the indicated base, with exclusive access and a fresh
output path. Run Make in this reporting checkout. The recipe acquires
a directory lock and reverses patches between builds. Check the lab
before reuse if interrupted.

```sh
unset SCHED_WORK SERIAL37_SCREEN
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
out="$(mktemp -d)/live"
taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-serial37-live \
    TRACE_FRAME_LAB="$lab" SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-serial37-replay SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-serial37-screen SCHED_WORK="$out"
```

Omit SCHED_WORK for archived replay. The cost screen exits nonzero
on any candidate miss. Run regression checks independently.

```sh
make GUEST_OS=none qualification-trace-asymmetric-replay qualification-trace-four-replay
taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Timing results

**Keep stock.** Only serial37-3 met all six limits. Neither control
met all six in any run. Each cell shows median throughput loss / p99
latency increase in percent. Negative values denote improvement.
The strict limits are 5% and 10% respectively. The verdict uses
unrounded values from the [nine reports](costs.jsonl).

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| serial37-1 | −0.15 / −42.18 | 2.50 / 53.71 | 3.09 / 54.01 |
| serial37-2 | 6.17 / 134.75 | 1.90 / −25.49 | 1.79 / −25.37 |
| serial37-3 | 3.31 / −88.27 | 1.82 / −15.75 | 2.15 / −15.73 |
| asym-1 | −2.25 / 2.94 | 10.69 / 15.59 | 8.91 / 15.61 |
| asym-2 | 0.85 / −90.90 | 39.59 / 34.00 | 38.03 / 33.88 |
| asym-3 | 9.94 / 2377.61 | 45.81 / 24.55 | 45.64 / 24.56 |
| stock-1 | −4.45 / 1336.70 | 5.70 / 4.58 | 5.76 / 4.58 |
| stock-2 | 5.51 / 1449.89 | −0.91 / 21.57 | −1.00 / 21.58 |
| stock-3 | 7.49 / 5674.01 | 0.54 / 0.03 | 0.43 / −0.06 |

In serial37-1 the batch alone crossed the combined p99 limit in
generations 20, 33, 79, 88 and 89. In serial37-2 direct latency had
already crossed its limit by IPC return in generations 1, 57 and 68.
At these fixed measurements even removing all direct post-return work
would leave both misses. A later design needs to address time inside
the synchronous calls as well as publication. These are elapsed-time
bounds. They do not establish a scheduler cause.

## Paired batch delays

For each generation, classify both batch intervals at the common
25 ms threshold (1,562,500 ticks inclusive). Odd generations trace
first and even generations trace second as specified by
[batch_probe](../../../../tests/child-spawn/parent_pd.c). Each row
below sums the two order strata in PAIRED_DELAYS across three boots.
This exploratory diagnostic was added during collection and does
not affect acceptance.

| Profile | Neither | First only | Second only | Both |
|---|---:|---:|---:|---:|
| stock | 14 | 93 | 136 | 57 |
| asym | 0 | 12 | 33 | 255 |
| serial37 | 5 | 55 | 78 | 162 |

Every asym pair with just one interval at or above 25 ms had the
traced batch in that interval, including all 12 first-only and 33
second-only cases. For serial37, 63 of 133 such intervals were
traced. Fewer pairs above the threshold in both arms did not ensure
a pass. The threshold does not count refills.

## Checks

All [eleven launches](live.gz) passed protocol checks, including RX
pressure and stock restoration. [Replay](replay.gz) passed and the
[cost screen](screen.gz) returned 2 as required. Separate private
copies replaced asym-2 with the earlier [asym-2](../trace-asymmetric/paired/asym-2.log.gz)
or changed the first hash digit in serial37-3.elf from 4 to 3.
Replay rejected the [reused control](recycled.gz) and [changed requester](changed.gz).
The [boundary test](component.gz), [two earlier replays](prior.gz)
and [host regression](host.gz) passed with 715 focused tests and 195
ignored in the latter. The isolated lab was clean after restoration.
No change to production target code, OS gate, 30-boot qualification
credit or hardware claim.
