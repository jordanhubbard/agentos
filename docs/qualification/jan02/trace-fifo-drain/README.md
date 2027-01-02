# Grouped serial WRITE delay under FIFO pressure

[Criteria](criteria.txt) · [Order](order) · [Raw captures](paired/) · [Results](results.jsonl)

Each Arm virt QEMU TCG boot used one vCPU and 100 alternating generations
under seL4 MCS pool pressure. Both profiles keep 4% budgets, 56 extra
refills, plain and traced STATUS and 64-decision batches with four denials.
Serial gets 500 µs per 12.5 ms (half) or 1000 µs per 25 ms (25).
Requester and collector retain 1000 µs per 25 ms.

The collector timestamps one grouped WRITE per 75 or 94 byte snapshot
and puts 56 bytes of measurements in consumed space before releasing
the tail. The requester reads after acquiring the tail. This exposes
timing and may perturb scheduling. Keep this patch private to the lab.
The reader checks nested scan, receipt and IPC intervals and clips to
Signal through requester finish. All times include scheduling delays.
Post-call time includes stamp stores, tail release and possible waits.

| Boot | Batch median rate loss % | p99 increase % | Loss removing call % | Loss removing entire tail % | >=12.5 ms before / in / after call |
|---|---:|---:|---:|---:|---|
| half 1 |30.75|-46.66|19.91|1.07|0 / 7 / 2|
| half 2 |31.79|52.70|0.44|-0.55|0 / 7 / 2|
| half 3 |32.01|145.28|8.02|-0.51|0 / 8 / 1|
| 25 1 |0.52|23.01|-0.19|-0.47|2 / 8 / 2|
| 25 2 |0.91|-0.05|0.15|-0.17|2 / 6 / 1|
| 25 3 |1.62|25.03|0.98|0.52|4 / 5 / 1|

Rerank all 100 batches with plain fixed after each subtraction.
Whole-tail subtraction was added after seeing initial ranks and is
exploratory. In two half boots removing only IPC leaves over 5% median
loss. Even removing the entire tail leaves p99 misses in four boots.
Investigate scheduling across the full batch before optimizing WRITE.
None of these adjusted values predicts a changed schedule. No promotion
or 30-boot acceptance for [#492](https://github.com/jordanhubbard/agentos/issues/492).

## Repeat

From a fresh archive with Rust dependencies cached, generate the ignored
lockfile first. Both first archive attempts stopped at the missing lock.
The replay guard checks that both private trees equal the corresponding
previous FIFO experiment plus the same probe. It was run separately
after capture and is now a prerequisite. All seven launches exited zero,
including restored stock. Host tests passed 773 with 222 ignored.
The three earlier FIFO replays passed.

```sh
cargo generate-lockfile --offline
make GUEST_OS=none qualification-trace-fifo-drain-replay
```

For fresh capture use the previous FIFO lab prerequisites and a dedicated
clean checkout of [base](base) in TRACE_FRAME_LAB with the four-board SDK.
Set SCHED_WORK to an unused absolute path and export both variables.

```sh
taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifo-drain-live
make GUEST_OS=none qualification-trace-fifo-drain-replay
```

After lock generation the first positive replay failed because Git
ignored the .elf text hash lists. Including those seven lists restored
[exact replay](final.gz) of all six FIFO_DRAIN reports. Substituting
fifo25-1 serial output for fifohalf-1 [failed](mutant-2.gz) on image identity.
