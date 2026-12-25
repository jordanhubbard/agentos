# Early collector notification under Arm serial pressure

Decision for [#492](https://github.com/jordanhubbard/agentos/issues/492).
Keep this as a laboratory image. Some direct records were consumed before
batch publication, but none of three integrated trials met all cost limits.
The production writer and ordinary paired test retain their publication policy.

## Experiment

On 6385d083 the previous [series](../trace-status-reply/README.md) had
one timeout before the final notification. Test whether the existing
collector can drain the direct record while its writer is still collecting
the 64 decisions of the next traced batch. See criteria.txt and
copy-criteria.txt for the pilot gates. Use one QEMU virt AArch64 TCG vCPU,
the SDK in tools.txt, no guest OS and unchanged 2 ms per 50 ms reservations.
The host was shared with other builds and QEMU processes.

From the configured build environment run

    taskset -c 24-27 make -j4 test-trace-early QEMU_TEST_TIMEOUT=300
    taskset -c 24-27 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    taskset -c 24-27 make -j4 test-trace-adjacent QEMU_TEST_TIMEOUT=300
    cargo test --locked --offline -p xtask --lib trace_series::early -- --nocapture

Only the first image checks age before decisions 1, 17, 33 and 49.
At 6,250,000 ticks (100 ms) or later it can send one additional signal
on the existing capability. It retains all 100 final signals. Each
early-wake row gives generation, next decision (zero if unsignaled),
last checkpoint age, signal return age (zero if absent) and age when the
writer observed a caught-up tail before appending the batch (zero if
unobserved). All ages run from direct publication at 62.5 MHz.
The observation bounds consumption time. It cannot establish causality
or guarantee a 100 ms service time during synchronous calls or plain work.

## Results

Percentages give median rate loss / p99 latency increase. Each pair must
be strictly below 5 / 10 for cost acceptance. A successful Make run here
checks protocol and coverage. Costs are evaluated separately.

|Capture|Caught up / extra signals|Direct|Batch|Combined|
|---|---:|---:|---:|---:|
|early1|18/18|3.08 / 1837.44|1.20 / 51.29|1.21 / 50.33|
|early2|7/7|2.65 / 816.34|0.99 / 0.45|0.92 / 1.50|
|early3|27/27|-4.58 / -43.95|0.94 / 36.69|1.97 / 36.70|
|paired|0/0|4.67 / 0.82|0.82 / 0.59|0.89 / 0.61|
|adjacent|0/0|11.79 / 13.62|22.13 / 102.66|22.90 / 102.64|

The first launch on CPUs 4-7 finished 100 samples without reaching the
threshold (maximum checkpoint age 6,042,745 ticks). It failed coverage.
These small trials cannot establish an aggregate improvement.

Earlier disposable builds on CPUs 20-23 ran test-trace-paired in order
A1 B1 B2 A2 A3 B3. A was the baseline and B applied early.patch.gz.
Only A2 passed all six costs. B observed 16/16, 9/9 and 7/7 early drains,
but missed direct rate twice and direct p99 once. B also passed
test-serial-rx-pressure (rx). C added the [short copy](../../dec24/trace-icount/short.patch)
to B. C1 and C3 met costs, C2 missed direct p99 by a wide margin
(+451.23%). Keep those binaries separate from the integrated trials.

## Negative controls and regression

Apply each negative patch separately in a disposable copy using
`gzip -dc PATCH.gz | patch -p1` and rerun test-trace-early on CPUs 20-23.
Coverage depends on host scheduling.

* suppress removed the extra signal. None of 29 opportunities showed
  early consumption across 100 samples. Make rejected the run.
* lostfinal withheld the mandatory signal after observing early consumption.
  Serial output reached peer 8 and batch 7 before deadline failure at
  62,502,973 ticks. The injected build still timestamps the skipped call.
  The after_signal label in lostcheck.json identifies that code boundary.
* Replay the previous series by unpacking each numbered log into a
  directory beside its matching rc file and running
  `AOS_TRACE_REPLAY=/absolute/directory make qualification-trace-paired`.
  prior.json reproduces the generation 50 cutoff in boot 2 (29 functional
  boots, five complete cost passes). Replacing boot 2 with lostfinal.log
  and rc 1 gives lostcheck. Also replacing boot 1 with early1.log and
  rc 0 gives mixed.json.gz. The ordinary reader explicitly excludes
  experimental transport and reports 28 functional boots.

Compressed logs retain launch output and serial captures. Files ending
in rc give exit status. Successful boots include image digests. base.gz
and host-source.gz identify input objects. The first host and gate runs
lacked the previous series fixture in a scratch checkout (no-fixture logs).
After restoring the fixture, make test-host passed. The Rust run passed
553 tests with 15 ignored. The two focused replay tests passed.

The restored make gate passed 47 board checks (27 AArch64, 10 x86_64,
10 RISC-V), including two-guest VNET routing and durable reconciliation.
See gate.log.gz and vnet.tar.gz for the run and selected guest evidence.
These are emulator regressions. They do not qualify physical installation,
guest migration on new hardware or the serial cost target.
