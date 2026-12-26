# Release waits and paired UART writes

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Replay](../../../../xtask/src/qualification/trace_syscalls.rs)

## What happens between repeated entries?

The [previous observer](../trace-syscalls/README.md) counted long
windows with repeated entries. This replay counts every consecutive
pair of entries by the same endpoint in each tagged request window,
including short windows and multiple pairs in one request. The
[results](retries.json) list Call followed by ReplyRecv statistics
per recording. Untagged runs are excluded from attribution.

|Recording|Call pairs|With ≥25 ms wait|ReplyRecv pairs|With ≥25 ms wait|
|---|---:|---:|---:|---:|
|same-legacy|2988|237|67|15|
|same-compact|2650|224|23|3|
|same-passive|0|0|0|0|
|role-legacy|3277|271|56|10|
|large-compact|5225|267|52|4|
|role-passive|0|0|0|0|

Every pair enclosed a complete enqueue and wake of that endpoint.
No pair enclosed a return to the other endpoint at the observed ERET
sites. This supports checking scheduling before investigating duplicate
delivery. The observations cannot establish why a particular kernel
path retried. The durations include emulator and host scheduling costs.
Keep builds separate. Zero pairs in caller-funded runs still coexist
with long waits elsewhere.

## Combined experiments

Both use the [paired UART collector](../serial-overflow/collector/coalesce.patch).
It retains tags on both lines and flushes before publishing the ring tail.
The [joined profile](data.jsonl) adds [compact caller-funded status](../trace-roundtrip/combined.patch)
with the default accelerator. The [short profile](short.jsonl) keeps
active serial and full frames and adds [bounded append](../trace-median/short.patch).
These are separate emulator experiments. Attribution to any one change
would require additional controls. Each cell shows median rate loss /
p99 increase in percent, using the guest counter.

|Boot|Individual|Batch|Combined|
|---|---:|---:|---:|
|[joined-1](joined-1.log.gz)|19.41 / -35.23|31.94 / 0.44|25.21 / 0.42|
|[joined-2](joined-2.log.gz)|7.14 / -97.57|34.28 / 4.23|30.48 / 6.35|
|[joined-3](joined-3.log.gz)|0.61 / -99.72|-0.22 / 1.80|-6.70 / 1.77|
|[short-1](short-1.log.gz)|6.71 / -31.60|0.62 / 27.32|0.76 / 27.40|
|[short-2](short-2.log.gz)|21.47 / -1.42|-2.30 / 0.34|-2.27 / 0.37|
|[short-3](short-3.log.gz)|-18.67 / 2.76|-0.19 / 27.66|0.57 / 27.66|

All six boots passed the protocol and deadline checks. Only joined-3
met every cost limit. Neither profile advances to 30 boots. The short
profile met the batch median limit every time, but missed batch p99
twice. The joined profile met all p99 limits and missed all three
median limits twice. Keep the production build unchanged.

## Reproduce

Start with two clean private checkouts of e175d27905 and the
[paired environment](../trace-paired/README.md#procedures) with the
[qualification lock](../trace-capacity/qualification.lock) as Cargo.lock.
[Source hashes](base.gz) precede the patches. Set PROFILE to joined or
short in the respective checkout. Use the ordinary Cortex-A57 Arm virt
TCG configuration with release SDK v0.8.0. No observer runs in these boots.

```sh
set -eu
ulimit -c 0
unset AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_SCHED_PROBE AOS_SCHED_OUT
d=docs/qualification/dec24
case "$PROFILE" in
  joined) git apply "$d/trace-roundtrip/combined.patch"
          git apply "$d/serial-overflow/collector/coalesce.patch" ;;
  short) git apply "$d/serial-overflow/collector/coalesce.patch"
         git apply "$d/trace-median/short.patch" ;;
  *) exit 2 ;;
esac
for n in 1 2 3; do
    timeout -k 20 540 taskset -c 4-7 make test-trace-paired QEMU_TEST_TIMEOUT=300 >"$PROFILE-$n.log" 2>&1
done
```

Replay the stored recordings and timings on the current checkout with
`cargo test --locked --offline -p xtask --lib trace_series::calls::syscalls`.
The [first replay](early.log) lacked the previous summary file in the
scratch checkout. Copying the complete fixtures restored the check.
The tests compare all prior interval counts, the new per-role counts,
image identities and the nine timing objects for each candidate. Both
profiles must be rejected by the ordinary paired measurement parser.

[make test-host](host.log.gz) passed on [these sources](host.gz).
[Full xtask](xtask.log.gz) passed 499 with 10 ignored. No new OS gate or physical qualification.
