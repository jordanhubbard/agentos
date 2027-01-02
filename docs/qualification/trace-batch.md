# Serial IPC under pool exhaustion

[Seventeen serial entries](jan02/trace-fifo15/) passed two of three
initial boots and one of three on repeat. Both initially passing boots had slower plain batch medians than
all three FIFO25 controls. Keep the production schedule unchanged.
Run `make GUEST_OS=none qualification-trace-fifo15-replay`.

[Limiting serial refill capacity alone](jan02/trace-fifo3/) preserved
direct costs within limits across three FIFO25 trials. Traced batch
medians rose to 48–49 ms against 25–26 ms plain. Keep stock.
Run `make GUEST_OS=none qualification-trace-fifo3-replay`.

[Grouped FIFO output with 25 ms collector refills](jan02/trace-fifo25/)
met batch and combined median limits in three boots. Two missed both
longer-scope p99 limits and the third missed direct costs. Keep stock.
Run `make GUEST_OS=none qualification-trace-fifo25-replay`.

[32 ms serial service](jan01/trace-serial32/) passed direct and batch
separately in trial three but missed combined median in all three boots.
Keep stock. Run `make GUEST_OS=none qualification-trace-serial32-replay`.

[Four STATUS calls per iteration](dec31/trace-four/) retained the same
64 synchronous requests per batch. All three candidates missed batch and
combined p99. Two also missed direct p99 by IPC return. Keep stock. Run
`make GUEST_OS=none qualification-trace-four-replay`.

Removing measured [guest budget retry intervals](dec31/trace-retry-ranks/)
from traced batches alone would put all nine diagnostic boots inside both
longer-scope limits. Symmetric removal would leave all nine outside at least
one limit. Reproduce with
`make GUEST_OS=none qualification-trace-retry-ranks-replay`.

[Inline peer copies](dec31/trace-inline/) removed the library calls in
both exercised direct prefixes. One of three passed. Each failing boot
had seven batches above its p99 ceiling. Keep stock. Run
`make GUEST_OS=none qualification-trace-inline-replay`.

[Direct writer prefixes](dec31/trace-prefix/) kept the grouped collector
ELF identical. Neither modeled contiguous prefix used the inline paired
stores. All three trials missed direct costs. Keep stock. Replay with
`make GUEST_OS=none qualification-trace-prefix-replay`.

[Paired Arm STATUS transfers](dec31/trace-pair-words/) reduced the
requester tail clear from four stores to two. All three candidate
boots missed direct p99. Keep stock. Reproduce with
`make GUEST_OS=none qualification-trace-pair-words-replay`.

[Halving the serial period](dec31/trace-serial10/) cut long traced
ReplyRecv waits from 155 to 9. More frequent refusals doubled the total
serial retry time. No candidate passed all costs. Reproduce with
`make GUEST_OS=none qualification-trace-serial10-replay`.

[Proportional refill capacity](dec31/trace-refill-pair/) preserved the
three active reservations. Both control and candidate missed at least
one cost limit in all three boots. Keep stock. Run
`make GUEST_OS=none qualification-trace-refill-pair-replay`.

[Kernel admission](dec31/trace-budget-edges/) localized sender queue
time in 15–25 ms calls to budget retries on both arms. Most requester
wait time followed a positive remainder below the execution minimum.
Run `make GUEST_OS=none qualification-trace-budget-edges-replay`.

[Release queue overlap](dec31/trace-queue-edges/) covered 99.05% of
host wall time in traced 15–25 ms batch calls in three diagnostic boots.
Most overlap occurred on the requester before handling and on serial
after encoding. Run `make GUEST_OS=none qualification-trace-queue-edges-replay`.

[Service timing](dec31/trace-status-edges/) put 2.45% of elapsed
traced STATUS ticks for 15–25 ms batch calls inside the measured
handler interval. [Sporadic serial replenishment](dec31/trace-unblock/)
at the same 20 ms period missed batch p99 on all three ordinary trials.
Keep the unchanged gate. Replay both checks with
`make GUEST_OS=none qualification-trace-status-edges-replay qualification-trace-unblock-replay`.

[20 ms serial scheduling](dec31/trace-serial20/) reduced the number of
traced STATUS intervals reaching 25 ms in diagnostic runs. Their summed
elapsed time stayed near 9.6 s. All three ordinary candidates missed
direct rate and batch p99. Run `make GUEST_OS=none qualification-trace-serial20-replay`.

[Measured batch phases](dec31/trace-deep-phases/) leave four of six
diagnostic boots outside the cost limits even after crediting every
tick after decision 64. Reproduce the fixed-sample bounds with
`make GUEST_OS=none qualification-trace-deep-phases-replay`.

[Requester period and paired writes](dec31/trace-deep-group/) compares
all four combinations with the same requester binary. The first two
combined boots met direct limits and missed batch p99. The
[aligned requester with paired writes](dec31/trace-joined/) missed
direct p99 on all three boots. In two, even zero cost after IPC return
would have left a direct miss at fixed timings. Keep the current
implementation. Reproduce the two comparisons with
`make GUEST_OS=none qualification-trace-deep-group-replay qualification-trace-joined-replay`.

[Short retained child budgets](dec29/trace-retained-burst/) shortened
100 replacements to 11.45–11.94 guest seconds with cooperative Yield.
One of three met every cost limit. Both direct tail misses already
exceeded the threshold by IPC return. Reproduce with
`make GUEST_OS=none qualification-trace-retained-burst-replay`.

[Same-turn label reuse](dec29/trace-turn-tag/) cut formatting from two
to one for paired records drained together in host tests. Only one boot
per build met all timing limits. The stock collector remains in use.
Run `make GUEST_OS=none qualification-trace-turn-tag-replay`.

[Bounded suspension before probing](dec29/trace-frozen-child/) moved
work into admission. Neither trial met costs and both had longer
lifetimes than the controls. Run `make GUEST_OS=none qualification-trace-frozen-child-replay`.

[IRQ binding and requester yield](dec29/trace-irq-turn/) missed costs in
four of six diagnostics. The schedule checker rejected all six as expected.
Run `make GUEST_OS=none qualification-trace-irq-turn-replay`.

[Early child suspension](dec29/trace-park-poll/) reached 12 of 100 children
with one poll and 33 with two. Both missed the cost target. The stock
image was restored. Run `make GUEST_OS=none qualification-trace-park-poll-replay`.

The [30-boot bounded wait campaign](dec29/trace-bounded/) passed all
protocol checks. Seven boots met all cost limits. With measured IPC
and batch times held fixed, removing direct post-return work would
recover no additional complete boots. Run
`make GUEST_OS=none qualification-trace-bounded-replay` to reproduce
the cost failure and challenge the endowment count on a scratch copy.

[Bounded waits with a fresh child context](dec29/serial-child/) cover
the ordinary serial parent and a deliberately silent generation 50.
The parent reaped the silent child in 2.003 guest seconds after the
probes and finished all 50 replacements. The ordinary RX control missed
batch and combined throughput limits. The diagnostic boot is excluded
from the 30-boot cost gate. Run `make test-serial-rx-timeout` and
`make GUEST_OS=none qualification-serial-child-replay`.

The [cursor probe](dec29/trace-even-span/) observed odd addresses on
all 100 direct records. The first trial's even-only stores never ran
on that trajectory. A revised writer copied one leading byte before
nine aligned pairs and used in-place decisions where space permitted.
Two boots met both direct limits. All three failed batch and combined
costs. Retain stock. Use `make GUEST_OS=none qualification-trace-cursor-replay`
for functional checks and `qualification-trace-cursor-screen` for cost.

[Packing 64 decisions into one register](dec28/trace-decision-mask/)
preserved ordered outcomes and sustained RX with both private layouts.
Alignment reduced 64 byte stores to four paired stores. Neither variant
met all cost limits in any pilot. Keep the ordinary writer. Run
`make GUEST_OS=none qualification-trace-mask-replay` to verify 13 boots
and `qualification-trace-mask-screen` to reproduce the cost failure.

[Joint STATUS timing checks](dec28/trace-span-fit/) rejected impossible
peak placements. On one of three fresh diagnostic boots even shortening
the longest allowed and denied calls in every traced batch to one tick
each would leave combined p99 above the limit. The ordinary control
missed direct p99 by IPC return. Keep the original limits and run
`make GUEST_OS=none qualification-trace-span-fit-replay` for the captures.

The [37 ms requester](dec28/trace-phase/) missed batch p99 in all
three boots, as did both 40 ms and stock controls. Replaying elapsed
differences showed more 40 ms than 37 ms matches in the 37 ms trial.
Retain the stock schedule. Use `make GUEST_OS=none qualification-trace-phase-replay`
to check all 11 captures and `qualification-trace-phase-screen` to
reproduce the rejected performance verdict.

[Varying collector refills independently](dec28/trace-collector-refills/)
left all 12 paired pilots outside at least one cost limit. Both sustained
RX boots passed and the original image was restored. Run
`make GUEST_OS=none qualification-trace-collector-refills-replay`.
Paired series now include `minimum-generations.json` with the fewest
samples that would need to improve in each of three separate scenarios.
The measured verdict remains unchanged.

[Silent child recovery](dec28/trace-child-timeout/) exercises timeout,
teardown and replacement under the retained CPU reservation. Run
`make test-child-budget-timeout QEMU_TEST_TIMEOUT=300` and
`make GUEST_OS=none qualification-child-timeout-replay`. Both the fault
and its cooperating control stay outside the ordinary cost gate.

[Reusing the last drained position](dec28/trace-drain-credit/) passed
the protocol checks but missed direct rate limits on all three pilots
by IPC return. Keep the existing writer. Run
`make GUEST_OS=none qualification-trace-credit-replay` for host
equivalence, all six paired boots, sustained RX and stock restoration.

[Requester Yield before the first call](dec28/trace-admission/)
missed direct limits on all three diagnostic boots. The same replay
checks the prior writer's host comparisons, collector fault and client
isolation runs. Run `make GUEST_OS=none qualification-trace-turn-replay`.
Keep the existing scheduler and writer.

[Aligned word stores](dec28/trace-words/) met all cost limits on one
of three candidate boots. Keep the existing writer. Reproduce with
`make GUEST_OS=none qualification-trace-words-replay`. Paired series
now emit `direct-budget.json` with per-boot limits on a hypothetical
constant post-IPC cost in ticks. A negative limit means the measured
IPC intervals already preclude that target. The ordinary verdict uses
the measured calls. Two historical 30-boot replays check the new
report against the archived serial captures.

[Retaining a single context](dec28/trace-context-reuse/) bounded
the observed charge at all 300 teardown checkpoints across three
Arm QEMU boots. Run `make test-child-budget-reuse QEMU_TEST_TIMEOUT=300`
or `make GUEST_OS=none qualification-trace-context-reuse-replay`.
This separate profile does not count toward ordinary latency acceptance.

[Spawned child CPU accounting](dec28/trace-child-budget/) found 7.21%
charged across 300 stock child lifetimes despite a nominal 1% reservation
per fresh scheduling context. Shortening the burst reduced the observed
share to 1.07% in a separate diagnostic series. None of the three
ordinary candidates passed all timing limits. Keep stock and replay
with `make GUEST_OS=none qualification-trace-child-budget-replay`.

[A single pair capacity check with child Yield](dec28/trace-yield-space/)
met batch and combined limits on all three unmarked pilots. None met
both direct limits. Both p99 misses were already present by IPC return.
Keep stock. Run `make GUEST_OS=none qualification-trace-yield-space-replay`
to replay both pilot orders, the failed RX marker and corrected RX run.

The [fixed STATUS receiver](dec28/trace-idle-call/) rejected an
injected counter and reduced code size, but all three candidates
missed direct cost limits. Keep stock. After Cargo dependency setup,
run `make GUEST_OS=none test-trace-idle-call-host qualification-trace-idle-call-replay`
to compare the decoders and replay the fault, paired and RX boots.

The [20 ms requester trial](dec28/trace-request20/) eliminated observed
retry windows of at least 25 ms but increased cumulative retry time
from 518 to 857 ms over 600 calls per schedule. All three ordinary
candidates missed cost limits. Keep stock. Use
`make GUEST_OS=none qualification-trace-request20-replay` to see
RETRY_TOTALS by arm and PILOT_RANKS by boot and scope.

The [requester wake probe](dec28/trace-retry-clock/) found at least
25 ms of refill eligibility delay in 17 of 20 long Call retry windows.
The other three included extra wakes. Use
`make GUEST_OS=none qualification-trace-retry-clock-replay` to inspect
the failed checks and separate release timing from later delays.

The [dual refill trial](dec28/trace-dual-eight/) halved observed Call
retries across three diagnostic boots per profile. Deliveries taking
at least 25 ms increased from 12 to 17. No ordinary boot met all six
limits. Keep stock and replay with
`make GUEST_OS=none qualification-trace-dual-eight-replay`.

The [shared STATUS call and in-place decisions](dec28/trace-span-call-series/)
passed all 30 functional checks. Only boots 14 and 18 met every cost
limit. Keep the stock implementation. Reproduce both recorded failures
with `make GUEST_OS=none qualification-trace-call-series-replay qualification-trace-span-call-series-replay`.
For ordinary paired runs, costs.json lists the boot numbers missing
measurements, exceeding each limit or satisfying all six. The full
qualification verdict remains in result.json.

The [RX deadline replay](dec28/trace-rx-space/) checks three failed
gates and the adjacent producer trial. On new paired drain failures,
look for `[xtask:test] trace drain failure` immediately after the
serial footer. The JSON reports six guest tick intervals and the first
observed expired boundary. Keep the failure verdict even if a breakdown
is absent. Replay the captures with
`make GUEST_OS=none qualification-trace-rx-space-replay`.

[In-place decisions after a single reservation](dec28/trace-pair-span/)
met batch and combined cost limits in three paired boots. Direct
throughput missed once and direct p99 missed twice. Keep the stock
producer. Run `make GUEST_OS=none qualification-trace-pair-span-replay`
to replay the measurements and exercise collector visibility.

[Matching kernel budget checks to serial requests](dec28/trace-kernel-clock/)
found long requester Call retries in 12 of 14 slow deliveries under
the stock schedule. Eight extra requester refills reduced the observed
retry count from 90 to 34 per 600 calls. All three uninstrumented
candidates missed both batch and combined cost limits. Keep stock.
Run `make GUEST_OS=none qualification-trace-kernel-clock-replay`
to check the six diagnostic and six ordinary boots.

[Service and requester timestamps](dec28/trace-service-clock/) located
long delays on both sides of the STATUS handler. In the final three
diagnostic boots the receive timestamp preceded or matched the send
timestamp for 596 of 600 requests. Five deliveries still took at least
25 ms after both timestamps. Replay all nine diagnostic boots with
`make GUEST_OS=none qualification-trace-service-clock-replay`.
The qualification reader excludes these instrumented runs.

The [joint producer and collector trial](dec28/trace-both-ends/)
missed the direct rate limit on all three candidate boots. In two
the cost already exceeded the limit at IPC return. Keep stock.
`make GUEST_OS=none qualification-trace-endpoints-replay` checks the
seven captures, stale generations and collector snapshots before,
between and after two publications at all 4,080 offsets.

[Checking space once for two records](dec28/trace-pair-space/)
met the direct cost limits on three paired boots. Two missed batch
limits and the separate sustained RX boot missed direct limits.
Keep the original writer. The host suite now exercises concurrent
publication through loss counter wrap and 50,000 record pairs.
Run `make GUEST_OS=none qualification-trace-pair-space-replay`
to compare the archived images and exercise the candidate writer.

The [eight serial RX boots](dec28/trace-rx-adjacent/) met the drain
deadline. Only one met every cost limit. Replay the eight captures and
two earlier deadline misses with
`make GUEST_OS=none qualification-trace-rx-adjacent-replay`.
The live launcher also checks each IRQ against its expected batch.

The [four-decision trials](dec28/trace-quad/) met the one-second
deadline across 900 pairs. Neither four byte stores nor an aligned
word store passed every cost limit. Keep the original requester.
When an approval replaces a denial or vice versa, the host now
reports the first differing decision within the batch. Both the
batch and combined readers reject the capture.

The [packed STATUS header](dec28/trace-tagfast/) failed the direct
cost gate in all three repeat boots. One stock control passed all
limits. Keep the original service. The test parent now identifies
the exact malformed request on failure. Separate MR0 and MR1
narrowing faults stopped at challenges 10 and 11 respectively.

The [40 ms requester](dec28/trace-request40/) kept the same CPU share
and passed all three p99 limits on each of three boots. Batch throughput
loss ranged from 10.19% to 35.55%, above the 5% limit throughout. None
of the three stock controls passed every limit either. Keep stock.
Replay now separates elapsed times around both periods and reports
positive and negative paired differences by generation.

The [v3 batch diagnostic](dec28/trace-call-spans/) separates STATUS
wrapper time by outcome from the rest of the decision loop. In boot 2
removing the complete publication tail in replay still left combined
p99 19.83% above baseline. One of the two slowest generations spent
2,756,037 ticks outside the wrappers before append. The other included
a 2,981,766-tick direct call and its publication. The ordinary paired
boot missed direct p99. No qualification change.

The [two-record collector](dec28/trace-twin/) and shared STATUS
requester passed all three batch throughput checks but missed batch
p99 on every boot. Keep the stock collector. The host bridge now
checks BUSY receipts and exact recovery output at all 319 incomplete
prefixes and across the boundary between two tagged records.

[Child Yield with a shared STATUS call](dec28/trace-yield-call/)
missed batch p99 on two of three candidates and direct rate on two.
Keep stock. The replay checker now compares drain and contiguous window
columns across boots. It rejects truncated, reordered or noncanonical
peak and p99 phase rows while retaining peak-only historical reports.

[Short direct records with in-place batch decisions](dec28/trace-short-span/)
missed the batch cost gate. Keep the original producer and collector.
The live checker and replay now require complete delegation counters
and reject conflicting protection-domain rows.

[Combining the shared STATUS call with short direct events](dec28/trace-short-call/)
missed batch p99 on every candidate. Two direct throughput misses
were visible before publication. Keep the stock implementation.
Replay now rejects substituting a receive-pressure verdict for a
paired boot verdict and vice versa.

[A shared STATUS call with four register words](dec28/trace-mr-call/)
missed batch throughput on all three candidate boots. Two direct
rate misses were already present at IPC return. Replay now rejects
conflicting launcher verdicts anywhere in a boot transcript, including
before the serial dump and in guest output.

[Compact STATUS returns](dec27/trace-compact/) passed functional checks
but missed combined p99 on all three candidate boots. Stock remains.
Replay checks for reuse of either IPC timing column even when all four
total columns change.

[Separating the requester probes](dec26/trace-outline/) met deadlines
in all 600 generations. Only one of three candidates met every cost
limit. Replay now rejects reused timing columns and reports variation
across untraced stock controls separately from qualification.

[Short records with a 49 ms serial period](dec26/trace-window/)
met batch limits on all three combined trials. None met every limit.
Replay now compares both arms with separate stock boots and identifies
generations where individually acceptable segments miss in combination.

[Moving CPU time from collector to requester](dec26/trace-budget/)
preserved all 600 deadlines. Batch p99 missed on all six boots.
The reader rejects conflicting schedule fragments and checks host
overflow and recovery writes before accepting RX replay.

[Short direct records](dec26/trace-short-direct/) reduced observed median
time after STATUS return. Two candidates missed batch throughput.
The reader now rejects malformed tags that hid extra producer output.

[Additional requester refills with IRQ binding](dec26/trace-sporadic-irq/)
missed direct throughput on three of three candidates. Two already
missed at STATUS return. Paired series now report both direct limits
at that boundary in before-publication.json when IPC timings exist.

[Encoding STATUS before the next receive](dec26/trace-encoded/)
passed the one-second bound for all 600 generations. No candidate
met every cost. In 30 of 31 direct p99 misses across 105 earlier
pilot records, enough calls crossed the threshold before publication
to miss even with zero further work at those recorded timings.

[A shorter collector period](dec26/trace-quick/) met the deadline in all
600 generations. Neither schedule met all costs. A separate diagnostic
boot exceeded the batch p99 limit before signaling the collector.
The replay reader checks timing tokens and the distinct RX workload.

[Intermediate serial reservation](dec26/trace-mid/) met the deadline in all
600 generations. Direct median missed on every candidate. Traced IPC
alone exceeded the direct p99 limit on two of three candidate boots.

[Fixed tag delimiters](dec26/trace-fixed/) met the deadline in all 600
generations. Only one of three candidate boots passed every cost limit.
The configured test now checks both labels and loss at every name length
and ring offset. Production formatting is unchanged.

[Idle collector turns](dec26/trace-idle/) passed the one second deadline in
600 generations. Batch p99 exceeded the limit in all three candidate
boots. Configured-ring host tests now check loss without new payload.

[Longer requester and serial reservations](dec26/trace-duo/) reduced
the count of traced batches taking at least 25 ms from 199 to 73 of
300 per configuration. The number taking at least 100 ms grew from
68 to 73. No candidate passed every cost limit. Driver replay now
rejects deletion of the complete IPC series and its launcher summary.

[IRQ binding with a scaled requester](dec26/trace-blend/) completed
all 600 paired generations across three control and three experimental
boots. No candidate passed every cost. The longest candidate drain took
588 ms. The live scheduling verifier now rejects conflicting root records
for ordinary and pressure runs.

[Producer tag caching](dec26/trace-tags/) passed all protocol checks.
One of three candidate boots and one of three controls passed all costs.
Both candidate direct p99 misses were already present through STATUS return.

[Printable word scanning](dec26/trace-scan/) passed all protocol checks
but only one of three experimental boots met every cost limit. On the
last boot traced STATUS p99 alone exceeded the direct limit.

[Block copy trials](dec26/trace-blocks/) preserved the protocol on
nine boots. Only one passed all costs. Pilot replay also rejects
trailing gzip members that could conceal later failure records.

[Compiler pilot and p99 recurrence](dec26/trace-tune/) reports six
functional boots with six cost misses. Pilot replay now rejects ambiguous
timing records before parsing the metrics.

[Collector progress](dec25/trace-release/README.md) splits the wait
using private collector timestamps. Direct WRITE dispatch passed three
batch pilots but only one boot passed all six costs.

[Service period and drain latency](dec25/trace-service-period/README.md)
found 91 of 95 long post-decision phases after Signal returned. Neither
shorter serial periods nor polling before yield met every cost limit.

[Requester admission](dec25/trace-scaled/README.md) identified 21 long
returns, all with requester queueing after reply transfer. A longer
requester period and larger refill list passed direct costs in three
pilots but missed batch costs. Wider kernel margins also missed.

[Host memory and direct IPC](dec25/trace-resident/README.md) found
requester queueing in 23 of 26 long IPC intervals across six observed
boots. Three coincided with a driver queue entry and intervening reply.
Preallocation missed costs in all three uninstrumented pilots.

[Refill verification](dec25/trace-refill-balance/README.md) checks
the configured counts and flags for all three roles. A reduced requester
count previously passed the live check. Ten of 30 ordinary boots met
all costs. All 13 direct misses exceeded p99 during IPC alone.

[Short record publication](dec25/trace-span/README.md) reduced the
common measured direct write from 134 to 69 instructions. Nine of
30 boots passed all costs. Even removing all traced direct work after
return in replay leaves 14 direct misses. Issue #492 remains open.

[Requester code generation](dec25/trace-funded/README.md) reduced the
observed approval paths from 119–126 to 72–76 requester instructions
between STATUS calls. Five of 30 boots met every cost limit. The
active service remains in use.

[PL011 reply encoding](dec25/trace-reply/README.md) clears unused bytes
and decodes the STATUS slot after validating the header. The measured
allowed path fell from 219 to 108 driver instructions. Only five of 30
boots met every end-to-end cost limit. Issue #492 remains open.

[Requester replenishment](dec25/trace-fraction/README.md) missed costs
under caller funding. All 12 batch crossings in three additional boots
preceded Signal. Paired replay now reports the effect of limiting direct
IPC time in ipc-ceiling.json without changing the verdict.

[Final capture validation](dec25/trace-final/README.md) rejects a late
failure previously accepted by parallel probes. Two of 30 ordinary
boots met all costs. In 17 boots IPC alone already missed a direct
limit against the full plain measurement.

[Capture worker experiments](dec25/trace-pump/README.md) found that
separating worker affinity or coalescing reads did not reliably meet
cost limits. Live probes now reject a stopped capture worker. With
the ordinary transport, 30 boots met deadlines and only two met
every cost limit. Issue #492 remains open.

[Bounded PL011 capture](dec25/trace-tmpfs/README.md) caps each standalone
child probe at 1 MiB of serial data. File and socket receipts cannot
qualify together. Nine of 30 bounded boots met every cost limit.

[Single-pass collector](dec25/trace-one-pass/README.md) reduces host
CPU time on the two-line workload. All 30 ordinary Arm boots completed,
but only two met every cost limit. Issue #492 remains open.

[Full-width STATUS requests](dec25/trace-slot-request/README.md) zero
unused payload words before IPC. The injected-data regression passed,
as did all 30 protocol boots. Three met every cost limit.

[Direct IPC before publication](dec25/trace-matched/README.md) compares
labels and execution order in the same 30 boots. Separate identical-work
controls missed batch limits twice in three boots. No costs were adjusted.

[Authorized STATUS dispatch](dec25/trace-status-owner/README.md) removes
duplicate slot work. All 30 ordinary Arm boots passed functional checks,
but only two met all six cost limits. Issue #492 remains open.

[Shorter periods and launch order](dec25/trace-quanta/README.md) covers
six Arm boots and replays 30 earlier observations. Only one new boot met
all cost limits. Both experimental schedules stay out of the default.

[Direct TX slot formatting](dec25/trace-slot-output/README.md) removes
an extra scan and copy from ready tagged writes. The host dispatcher
test ran faster with both compilers. Only one of three updated Arm
pilots met every cost limit, so the performance gate remains open.

[STATUS transport and batch latency](dec25/trace-shape/README.md)
covers the four-register reply trial and shorter collector reservation.
All nine experimental boots passed the protocol and missed costs.
The reader now checks IPC row placement within each measured generation.

[Collector cursor and QEMU threading](dec25/trace-thread/README.md)
removes redundant remainder operations in the collector. The new
ordinary campaign passed all costs in 4/30 boots. Of 16 deadline
misses, 11 occurred before signaling the collector, three at signal
return, one after it and one in an untraced batch. The OS gate passed
47 checks. Issue #492 remains open.

[Deadline attribution and requester refills](dec25/trace-prefix/README.md)
checks for both records from each completed generation before assigning
a timeout to a later one. The archived campaign retained its nine
deadline failures. Neither refill setting qualified in the CPU comparison.

[Cortex-A57 and Cortex-A76](dec25/trace-core/README.md) both ran the
fixed pressure protocol on QEMU virt. The comparison uses identical
staged inputs and does not qualify either the Pi board or a cost series.

[Idle slot verification](dec25/trace-idle/README.md) rejects traffic on the
requester slot while the collector owns the output. In 30 boots, 21
completed and six met all costs. Eight deadlines expired before the
collector signal and one untraced batch missed its own deadline.

[Ordinary Arm peer timing](dec25/trace-ordinary/README.md) separates the
1% requester regression from the 4% paired cost requirement. Use
`make test-peer-pressure-ordinary` and `make test-peer-pressure` to compare
ordinary and historical short schedules on three waves of eight boards.

[Shared line rate](dec25/serial-baud/README.md) corrects STATUS after a
configuration change. One of three paired boots met all cost limits.

[Direct timeout diagnosis](dec25/trace-ringbuf/README.md) records the
first observed deadline crossing in images.json under direct_cutoff.
Invalid earlier decisions suppress timing attribution. QMP serial
buffering did not qualify.

[Cycle accounting](dec25/trace-lifecycle/README.md) adds the remaining
plain segment outside the traced drain interval to obtain a lower
bound for each generation. See cycle_floor in delivery.json. The
trace deadline applies only to the traced request through drain.

[Retention under stall](dec25/trace-halfword/README.md) checks every
fragment between the 32-write loss report and recovery. The old host
accepted a substituted byte in QEMU. Both live and replay readers now
check the retained payload. Keep the original append implementation.

[Deadline diagnosis](dec25/trace-skew/README.md) checks ordered peer and
batch records even on failed boots. A substituted approval before a
stall invalidates timing attribution. Neither staggered endpoint schedule
met the cost limits across three trials.

Run `make test-trace-equal QEMU_TEST_TIMEOUT=300` for the
[identical-work diagnostic](dec25/trace-equal/README.md). Two untraced
labels execute the same STATUS function. All three integrated runs
missed at least one p99 limit between those labels. This comparison
cannot replace ordinary paired measurements or excuse a cost miss.

[Combined record validation](dec25/trace-loop/README.md) independently
rejects a substituted approval at generation 32 in a captured Arm boot.
Splitting the two decision loops failed at least one cost on each of
three pilots. Keep the original loop and the full #492 gate.

[Publication limits](dec25/trace-aligned/README.md) show all three
batch p99 failures persisted through decision 64 in six diagnostic boots.
Aligned local encoding missed batch costs on all three separate pilots.
Run `cargo test --offline --locked -p xtask --lib publication_floor -- --nocapture`.

[Paired endpoint refill limits](dec25/trace-coupled/README.md) left
529 long groups versus 478 in the instrumented control. Run
`make qualification-trace-coupled-replay` to reconcile the six
diagnostic boots. No ordinary candidate qualified.

[Groups of sixteen decisions](dec25/trace-reservations/README.md)
accounted for 479 of 499 traced intervals of at least 25 ms in six
diagnostic boots. Use make test-trace-slices. Extending all three
scheduling periods together did not qualify a new profile.

[Serial STATUS freshness](dec25/trace-reuse/README.md) now requires four
exact transmit deltas and eight status snapshots in the IRQ pressure
image. Consecutive reply reuse missed all three direct rate checks.

[Post-return limits](dec25/trace-active/README.md) show that only one
additional complete boot could pass by reducing direct work after IPC
with other intervals fixed. The active sporadic scheduling trials did
not qualify a replacement policy.

[Every direct IPC interval](dec25/trace-intervals/README.md) is now recorded
in paired boots. All six direct p99 misses exceeded the limit before
publication. Six separate deadline failures occurred before the final
signal. Seven of 30 boots met every cost. Keep #492 open.

[Collector WRITE acknowledgements](dec25/trace-write/README.md) now require
a valid transport before counting delivery. Direct staging failed the
latency screen on all three boots. Keep ordinary staging.

[Delivery timing](dec25/trace-cadence/README.md) separates traced work,
intervening plain calls and transition time in delivery.json. Four of 15
experimental Arm boots met all six costs. Keep ordinary scheduling.

[IRQ and requester scheduling](dec25/trace-irq-refills/README.md) preserved
full-width STATUS checks. The receive pressure test now challenges 1,300
malformed calls and verifies every word of each rejection. Keep the
additional traffic separate from ordinary timing qualification.

[Register-based status pilots](dec25/trace-register-fields/README.md)
completed twelve Arm boots. Two met every cost. All six direct p99
misses already exceeded the limit through IPC return. The production
transport remains unchanged.

[Early collector notifications](dec25/trace-early/README.md) allowed the collector
to consume direct records before batch publication. All three integrated
trials missed at least one cost limit. Use `make test-trace-early` for
this experiment only.

[Checked status fields](dec25/trace-fields/README.md) reduced reply copying
in a disposable requester. One of three pilots met every cost target.
The paired series now writes cutoffs.json for deadline failures with
validated phase data. Times are cumulative from the traced direct call.
The ordinary requester and all timing limits are unchanged.

[Status receipt validation](dec25/trace-status-reply/README.md) checks the
raw PL011 reply in both timed arms. The series reader requires a current
receipt for each boot in images.json. Replays of older images still yield
historical measurements. The latest 30-boot series failed with one
deadline miss and only five complete cost passes.

[Bounded turns](dec25/trace-fair/README.md) reduced the records sent before a
pending peer from 18 to four in a synchronized Arm test. Run `make test-log-fairness`.
This measures service order. The paired cost limits remain separate.

[Repeated UART bursts](dec25/trace-irq-window/README.md) exercise input overflow during tracing in a separate QEMU image. Run `make test-serial-rx-pressure`. Three active-driver boots passed. Shortening the requester period with IRQ funding still missed paired cost limits.

[Native status replies](dec25/trace-native/README.md) and fixed-size append trials passed the protocol but met all costs on only two of six boots. The ordinary reader now compares ticks using strict integer bounds. Replaying all 30 original boots preserved every verdict.

[Joint p99 bounds](dec25/trace-handoff/README.md) now accompany paired series as savings.json. Four previous boots require reductions in both segments with the controls fixed. Shortening requester and collector periods together missed cost targets in all three new pilots. Keep the default schedule.

Paired and adjacent series now emit [ipc.json](dec24/trace-bounds/README.md) with conservative bounds on direct IPC p99 from the two validated phase records. Both records are required for qualification. The ordinary cost verdict still uses complete request durations.

[Arm floating-point state](dec24/trace-gpr/README.md) compares serial and requester code generation with explicit TCB flags. Owner calls disappeared for both endpoints in the combined diagnostic. The separate cost pilots still missed direct limits. Keep normal build and scheduling policy unchanged.

[End-to-end cutoff](dec24/trace-cutoff/README.md) uses the direct request clock throughout the paired wait. New boots must report priorities 150/225/235 after binding. Older receipts permit analysis but cannot meet the new priority requirement.

Standalone Arm pressure runs stage private copies of the loader and system image. Check [images.json](dec24/trace-images/README.md) alongside timing and authority reports. A missing, duplicated or inconsistent launch identity blocks qualification even if the timings pass.

The [fixed pressure test](dec24/trace-fanout/README.md) requires one group of 60 chunks, a refused 61st and revoked boundary slots in the paired image. Every qualifying series needs authority.json from the same serial streams. Historical timings alone cannot qualify the current harness.
The [adjacent workload](dec24/trace-contiguous/README.md) now requires the same pressure evidence as paired. The reader checks the receipt between the signal and batch completion markers. Earlier adjacent timings can be replayed but cannot qualify without this receipt.
The [later Arm serial changes](dec24/serial-authority/README.md) separate diagnostic pages and restrict input. The rebuilt driver passed all 30 functional runs and met all cost limits on 10.
The [full-width decoder](dec24/serial-header/README.md#standard-paired-cost) then passed 30 functional checks with 9 complete cost passes. The longer requester reservation failed all three pilots.
The [paired serial write trial](dec24/serial-overflow/README.md#paired-collector-experiment) met the batch and combined limits on three boots, but missed direct p99 twice.

See the [child scheduling experiment](dec24/trace-join/README.md) for nine diagnostic boots and the limits of changing notification order.

Use the [lab setup](runbook.md) on AArch64 QEMU virt. Run sequentially
in one checkout. The second command builds a separate test image.

```sh
unset AOS_TRACE_BATCH
make test-child-spawn QEMU_TEST_TIMEOUT=240
make test-trace-batch QEMU_TEST_TIMEOUT=240
```

The first uses the default scheduler and requires its own marker.
The second uses CHILD_SPAWN_TEST=2. Only this variant gives the parent,
serial service and log drain each 2 ms per 50 ms with extra refill slots.
It waits up to 30 seconds for the first collector drain during boot.
Neither setting applies to ordinary boot images.

The [parent](../../tests/child-spawn/parent_pd.c) checks 100 generations
under private pool exhaustion. In addition to the [direct experiment](followup.md#service-pressure-and-tracing),
the second image alternates which batch runs first. Both batches make
64 real serial status calls, of which four rotate through invalid slot
zero. The traced batch emits one line with generation and 64 ordered
admit or deny outcomes. The [host](../../xtask/src/cmd_test.rs) checks
the collector label, exact sequence, positions, counts, elapsed times in
ticks and the original 32 rejected writes under withheld notification.
A terminal parent failure now stops the wait immediately.

Each batch has one second including IPC, reply checks and, when traced,
append, notification and waiting for ring consumption. Prior direct trace
drain has its own second outside this interval. Direct timings end after
signal. Ring consumption can precede serial delivery. The host checks
eventual serial output. The guest counter runs at 62.5 MHz and includes
scheduling delays. Reciprocal median rate loss uses one minus the ratio
of control to traced median. P99 increase divides the 99th sorted traced
sample by its control equivalent and subtracts one.

## December 20 trials

|Runs|Budget per period|Outcome|
|---|---|---|
|1, 2, 6|10 ms per second|Deadline misses at generations 96, 76 and 95. Run 6 untraced took 1.010 s.|
|3, 4|1 ms per 100 ms|Both completed. Batch median rate loss 0.115% and 0.273%. P99 changed by −32.95% and +66.77%.|
|5, 7|1 ms per 100 ms|Missed drain at generation 84 and prior direct drain during startup respectively.|
|8, 9|250 µs per 25 ms|Both exceeded five seconds waiting for startup drain.|
|10, 11|1 ms per 100 ms|With separate startup wait, traced generation 13 took 1.401 s and control generation 33 took 1.102 s.|

The early experiments used development variants of test-child-spawn.
Runs 1, 2 and 5 were stopped manually after the serial failure. Runs
6 onward include early failure detection. Boot readiness alone did
not prevent misses. At least two failures involved untraced work.

## Separate images

The [source hashes](dec20/batch-source.sha256) match the six changed
build and implementation files used in all three final batch trials and
the default regression. The default passed its functional checks. Direct
notification reduced reciprocal median rate by 73.15% and increased p99 by
414.58%. The default trial followed cargo test -p xtask (180 unit and
two additional tests), make test-host and policy-check. Those passed
with remoteos-sdl skipped. The full earlier board gate is recorded in
[receiver qualification](receiver.md).

The first two 4% trials ran concurrently in separate checkouts. Each
checked 12,800 batch calls, including 800 denials, plus the direct probe.
The third started while the default test was finishing. These are
single-host QEMU measurements with host contention. See [raw timing
summaries](dec20/batch-costs.json) for control and traced ticks.

|Run|Median rate loss|P99 increase|
|---|---:|---:|
|12|2.516%|0.984%|
|13|0.0055%|0.460%|
|14|2.387%|74.505%|

All three passed the functional assertions. **M3 cost remains open.**
Run 14 exceeded the 10% p99 limit, from 199.60 to 348.31 ms. Direct
notification missed the 5% median rate target in every complete series.
The Make exit code covers functional assertions. Use within_cost_target
for each timing row independently. Three boots do not cover the required
30 paired runs. Producer-supplied outcomes cannot authenticate a hostile
client. Withholding notification exercises a stalled ring and recovery,
leaving actual collector death and authenticated readers open.

Private logs, serial captures, exit codes and SHA256SUMS are in
`_build/evidence/dec20-import/`. A missing timing series on a failed
boot is recorded as an empty array. Keep those failures when comparing
future scheduling changes.

## Collector fault and console contention

On December 20 a gate failed with the first peer record inside a CC
status line. CC emitted the prefix and hexadecimal value as separate
serial requests. The [CC logger](../../services/command-console/cc_pd.c)
now buffers fragments until newline or 256 bytes. The peer parser still
rejects the original combined line. The child test additionally requires
the complete CC status line. Longer messages and arbitrary diagnostic
producers can still interleave.

Run the separate image with `make test-log-collector-fault QEMU_TEST_TIMEOUT=120`.
Mode four of [the probe](../../platform/include/platform/log_isolation_probe.h)
makes log_drain write its read-only configuration immediately after its
initial drain. Root binds a special fault badge to the collector alone
and requires a data write at the config address. Root leaves the fault
unanswered. The host waits for this event before sending inspection
requests. CC fills its own ring, saves all data bytes, attempts 32 more
appends with notifications and checks the head, tail, exact loss delta
and retained data on repeated valid requests. The test observed three
successful ring checks, both CC and agentctl boot observations and
rejection of malformed requests. It exercises a faulted collector,
without a restart, automatic failover or proof of general availability.
The boot snapshot does not purport to report live thread health.

Use `make qualification-trace-series` for 30 new sequential boots.
`timings.json` separates functional and cost outcomes for every boot.
`summaries.json` binds each log digest to agreement between the ordered
launcher summaries and the recomputed costs. Every entry must match.
A null result means measurement extraction did not reach this check.
See the [fault replays](dec24/trace-summaries/README.md).
Replay a private capture with
`make qualification-trace-series AOS_TRACE_REPLAY=/absolute/path`.
Replay expects files 1.log through 30.log with matching .rc files
from `make test-trace-batch QEMU_TEST_TIMEOUT=240`. A partial set, a
nonzero exit or any failed threshold makes the suite fail. Replaying
the first four logs confirmed the incomplete-series failure path.
This checks observations from a trusted runner. Logs are mutable and
unauthenticated. Keep the replay flag clear for fresh runs.

### Aggregate visibility

The AArch64 ring composition used to return the number of registered
rings and total bytes to any caller holding the logging endpoint. This
allowed a producer to sample aggregate activity. The [v3 contract](../../kernel/agentos-root-task/include/contracts/log_drain_contract.h)
denies both legacy operations. The healthy CC test received invalid
operation and zero payload on each call and verified ordinary output
through the drain. The legacy non-ring implementation retains its status
API. The serial sink and its operator remain trusted across producers.
Scheduling and notification timing may still expose shared activity.

### Thirty-boot captures

The [first complete series](dec20/trace-series.json) has 30 verified
boots, each with 100 paired batches. That is 384,000 serial calls in the
batch portion including 24,000 denials. All boots passed the functional
oracle. Direct calls met both performance limits in **0/30**, batches
in **13/30**. The [suite failed](dec20/trace-series-VWyGKR.json) as
required. A separate [partial replay](dec20/trace-series-f8Gych.json)
also failed. The full replay source is the local
`_build/evidence/dec20-series/paired30` directory. Other virtual machines
were running during acquisition. Scheduler replenishment and TCG host
contention affect both sides of the comparison. Keep these effects in
the timing results.

### Serial delivery

The collector used to ignore serial replies. It now checks the label,
length, status and accepted byte count. Unconfirmed messages accumulate
in a saturating counter. Failure of the next loss notice suppresses the
new line and increments the pending count. A successful notice clears
it. There is no replay of a partially sent message. Debug output on
failure to open a slot remains an unconfirmed diagnostic path. The
counter is volatile and cannot report a permanent outage on that sink.

The first test build hit conflicting definitions of LOG_RING_MAGIC.
The local fallback now defers to the contract. The AArch64 healthy test
deliberately sent an invalid slot number after copying into its own
valid transfer slot. It required the driver's bad-slot response, emitted
one notice and resumed logging. The host test additionally truncates
two replies, including the first notice acknowledgement. A UART write
acknowledgement cannot establish delivery beyond the serial service.

The [fresh series](dec20/trace-series-direct.json) acquired another
30 complete boots directly through the Make entry point. All passed
functionally. Direct cost passed 0/30, batch cost passed 20/30. The
[aggregate gate](dec20/trace-series-yfW3wF.json) correctly failed.
The two series preceded serial acknowledgement accounting. Their
throughput and latency results do not characterize later binaries.

### Candidate cost gate

[The candidate series](dec20/trace-final.json) used the
[final implementation](dec20/final-source.sha256), including serial
acknowledgement checking. All 30 fresh boots passed the functional
oracle. The [cost gate failed](dec20/trace-series-x6jF2E.json).
The table reports medians across the 30 per-boot relative changes.
Each boot has its own sorted latency samples. No cross-boot pooling
or exclusion of slow boots was used.

|Path|Median rate loss|Median change in p99|Rate misses|P99 misses|Boots within both limits|
|---|---:|---:|---:|---:|---:|
|Direct|75.412%|157.206%|30|22|0/30|
|64-call batch|1.020%|0.298%|3|7|20/30|

The favorable aggregate batch median conceals ten failing boots.
Do not enable this as a default low-cost tracing configuration. The
test does not apportion service latency between counter reads, scheduling,
seL4 calls, collector work and host TCG contention.

### Two-span producer and recovery after truncation

The producer now computes free space from one acquired tail and writes
at most two contiguous spans. The header, capacity, notification and
one-byte reservation stay unchanged. `make test-log-ring-host` compares
all 4,080 offsets, six input lengths and six cursor gaps with the original
byte loop. It checks the entire page, including retained data and counter
wrap. Distinct parameters can coincide at boundaries.

On madmax, `make qualification-log-cost` measured 30 pairs of 100,000
16-byte writes per version. The median counter-plus-ring total fell from
[2,616,296 ns](dec20/cost-base.jsonl) to
[612,384 ns](dec20/cost-span.jsonl). These are separate Linux host runs.
They exclude the syscall, reader, target scheduler and UART and cannot
establish the M3 limit.

A separate failure appeared after an oversized append without a newline.
The previous collector reset its line before draining the retained prefix.
It kept 254 residual bytes. The first byte of the next record completed
that line and the next tag contained only `lean record after loss`.
The new marker failed on that build. The producer now publishes head
before the release increment on loss. The collector acquires loss before
head and clears an ambiguous fragment after processing the snapshot.
This may discard a genuine partial line in a scan reporting loss.
The counter has no offset and cannot locate every gap within a scan.
Untrusted producers can still forge their own text and loss counters.

Run the following in order with the [lab setup](runbook.md).

```sh
make test-log-rings test-log-isolation test-log-collector-fault test-trace-batch QEMU_TEST_TIMEOUT=240
```

The healthy case and all three client fault cases require the intact
`clean record after loss` under the operator's tag. The normal producer
never waits for drain. Only this diagnostic waits with a bounded yield
loop before its recovery append.

The [original split](dec20/collector-before.txt) failed the recovery
marker after 15 s. With the ordering and collector changes the
[six-boot run](dec20/collector-after.txt) passed. This includes the
collector configuration fault probe with 32 drops and the 100-generation
batch test. Sequences in these extracts use caret notation for ESC.

The [30-boot series](dec20/trace-span.json) for 9681d84901 used the
two-span implementation before the loss ordering and collector changes.
All 30 boots met functional checks. Direct notification passed both
cost thresholds on 0/30 boots. Its median rate loss was 74.084% and
median p99 increase 261.384%. Batching met both on 21/30 with median
rate loss 0.698% and p99 change −0.152%. The [aggregate failed](dec20/trace-series-GsyOqo.json).
Other tests were running concurrently. The one additional batch pass
relative to the older campaign does not establish a target improvement.
The later collector recovery run checks function only.

## Shared notification experiment

[Thirty control and thirty paired boots](dec24/trace-paired/README.md)
measure the effect of issuing a single wakeup for the direct trace and
the following 64 outcomes. The paired measurement separates individual
publication, shared drain cost and time to observed consumption. All
boots passed the functional checks. Both cost campaigns failed.

## Locating the direct latency limit

An [in-place writer](dec24/trace-span/README.md) removed the second
copy of each contiguous batch. Two of three pilots missed the individual
limits. The [paired p99 report](dec24/trace-rank/README.md) keeps the
original writer and identifies the two direct observations that set the
latency comparison. These are the second largest observations in each
mode, which can come from different generations. The IPC interval
includes descheduling. The measurements cannot partition CPU usage.

[Median attribution](dec24/trace-median/README.md) pairs all 100
individual observations per mode with time through IPC. The short-copy
experiment reduced observed post-return medians but missed the latency
limit without the additional diagnostics. Both changes remain experimental.

[Release queue residence](dec24/trace-wait/README.md) relates host
scheduler callbacks in a private QEMU experiment to the 200 individual
requests per boot. The probe is restricted to the pinned kernel and
header and grants no additional authority to the requester. Separate
sporadic requester trials use the original clock without the plugin.

[Shortening both endpoint periods](dec24/trace-dual/README.md)
missed batch rate in six boots. Separate instrumented runs found long
requester waits after the final reply in 106 of 300 traced batches.

[Deadline-limited polling](dec24/trace-cursor/README.md) checked
consumption without yielding and detected a withheld wake in six boots.
All missed the batch latency limit. The series reader now verifies
stall and recovery directly from the producer-tagged serial lines.

[Bounded PL011 polling](dec24/trace-uart/README.md) protects the
collector against a stuck full flag when register reads complete.
The paired boot still missed combined latency. [Two identical untraced
workloads](dec24/trace-controls/README.md) showed sensitivity of
combined p99 to run-to-run timing variation. Diagnostic logs are excluded
from normal qualification.

[Direct notification observations](dec24/trace-signal/README.md) correlate requester waits with collector dispatches. Extra scheduling context storage failed the direct cost criteria in three boots.

[Two-register collector writes](dec24/trace-short/README.md) passed malformed-frame and foreign-slot checks. The third boot missed the direct and combined cost limits.

[Serial-only scheduling trials and binding checks](dec24/trace-asym/README.md) retain the original 4% profile. Fresh runs require a post-bind receipt, and historical replay preserves timings with an explicit scheduling verdict.

[Contiguous status and decision batches](dec24/trace-adjacent/README.md) add a separate 65-call elapsed measurement for both modes. Use `make test-trace-adjacent` for one pressure boot. The `make qualification-trace-adjacent` campaign requires all previous costs plus both full-window limits.

[Register-only status trials](dec24/trace-register/README.md) preserved status fields and denial handling. Short messages still entered the slow path with the active serial service.
[Caller-funded service trials](dec24/trace-donate/README.md) reached the fast path with compact status requests. One of three compact runs missed both direct limits. Use `make test-serial-rx QEMU_TEST_TIMEOUT=300` for the separate UART regression.
[The repeated paired campaign](dec24/trace-rerun/README.md) retained two drain deadline failures. The host reader now checks the producer failure against the launcher verdict and reports the log digest. A separate laboratory replay measures packed decisions.

[Linux vCPU clocks and seL4 queue events](dec24/trace-preempt/README.md)
showed 19 long direct requests across three diagnostic boots. All 19
included a requester wait of at least 25 ms. Maximum runnable delay
across all direct and batch windows remained below 7 ms. These captures
do not change the ordinary campaign verdict.

The [full-frame Arm requester](dec24/trace-frame/README.md) passed
byte parity and all functional checks in three paired boots. All three
missed at least one cost limit. The [ordinary archive test](dec24/trace-rerun/README.md#full-ordinary-series-replay)
replays every successful log and both failures, including the original
exit receipts and guest order.

[Ring reuse and timing framing](dec24/trace-snapshot/README.md)
exposed interleaving of partial timing fields with UART output in
three early-release experiments. Keep the collector's synchronous
release boundary. The pressure requester now submits each numeric
row as one serial write. Live and archived batch checks require
alternating direct and batch decisions for all 100 generations,
including readiness, loss and recovery in the producer's stream.

The [framed requester campaign](dec24/trace-snapshot/README.md#ordinary-30-boot-campaign)
passed protocol checks and scheduling validation in all 30 boots.
Only nine passed all three cost comparisons. Offline replay matched
every sample and retained the failing cost verdict.

The [shared STATUS requester campaign](dec28/trace-call-series/)
passed all 30 functional checks. Three boots met every cost limit.
Only seven boots met both batch limits.
Keep the stock requester. Run `make GUEST_OS=none qualification-trace-call-series-replay`
to reproduce the cost failure and compare its supporting reports.
