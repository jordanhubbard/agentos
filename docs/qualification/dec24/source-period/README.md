# Source block scheduling during fenced ARM migration

[Issue 497](https://github.com/jordanhubbard/agentos/issues/497) ·
[Original series](../live-sockets/README.md#corrected-driver-result) ·
[Acceptance](../../acceptance.md)

The last original transfer spent nearly a second draining an operation
and missed the application deadline. Test whether more frequent CPU
replenishment for block_pd, blk_virt and virtio_blk can reduce waiting.
Each retains a 1% reservation. The default stays at 10 ms per second.
The experiment uses 2.5 ms per 250 ms or 1 ms per 100 ms. Launch and
replay require three matching root-task messages for the selected
period. The changes apply to the source only.

Use the [dual-lab setup](../live-fence/README.md#reproduce) and
a fresh local checkout for each period. These runs used two concurrent
labs on one Linux host with separate local drives. Each lab used seven
management VMs and two ARM QEMU boards. Timing includes host contention.
The workloads used the same ARM Linux guest profile and independent
storage and network ownership checks as the original series.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20
export AOS_FP_TARGET_SCAN=planned-parallel AOS_LIVE_BACKOFF=drain
export AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-250  # use live-100 in the other checkout
cargo xtask fetch-guest --profile buildroot.toml
make qualification-live-fence-series
```

Times are in microseconds. The application gap measures the interval
between workload receipts. The stop column bounds time through receiver
dispatch. A row passing both limits does not establish retry coverage.

|Trial|Transfer|Stop|Application gap|Attempts|Drain polling|Timing|
|---|---:|---:|---:|---:|---:|---|
|[q250-1](q250-1/transfer.json)|22339958|2394994|3671575|1|0|Pass|
|[q250-2](q250-2/transfer.json)|22882651|2660142|4327051|4|0|Pass|
|[q250-3](q250-3/transfer.json)|21965764|2596991|3813535|1|0|Pass|
|[q100-1](q100-1/transfer.json)|23898770|2543993|3890623|1|0|Pass|
|[q100-2](q100-2/transfer.json)|23522707|2549993|3836621|1|0|Pass|
|[q100-3](q100-3/transfer.json)|23311028|2687796|4160082|3|0|Pass|

Both campaigns failed the retry requirement. The [250 ms](sc250-series.json)
and [100 ms](sc100-series.json) runs passed functional checks in both
withdrawal orders. The second 250 ms run and third 100 ms run retried a
context export. No trial had a pending write when the source stopped.
There was no opportunity to observe a changed wait or a completed drain.
The original [250 ms exit](sc250-result.json) and [100 ms exit](sc100-result.json)
include cleanup. The six timings alone cannot establish a scheduling
improvement under pending I/O or justify a new default.

Replay from the repository root with each period separately.

```sh
e=$PWD/docs/qualification/dec24/source-period
for period in 250 100
do
  export FENCE_PAIRS=
  for i in 1 2 3
  do
    d=$e/q$period-$i
    FENCE_PAIRS="$FENCE_PAIRS $d $d/guest"
  done
  make qualification-check-live-fence
done
```

Each replay printed the same series JSON byte for byte and failed with
`no changed retry wait exercised`. In a disposable copy, changing just
the block_pd marker in q250-1/guest/source.serial to 1000/100000 failed
with `wrong source block reservation`. Removing the file also failed.

The [experiment](experiment.sha256) and [regression](checks.sha256)
inputs overlay 07bac136c6. The latter includes formatting and an extra
replay check for experimental bindings in default or unlabelled live
logs. The target binaries used identical source inputs. The
[host checks](host.txt) ran cargo test --locked --offline -p xtask
and make test-host policy-check in a private clone with the
[dependency lock](../guest-disk/qualification.lock).

The [OS gate](gate.txt) passed all 45 board checks. The 250 ms
profile also ran the [interruption scenarios](../live-fence/README.md#failure-injection)
with the environment above. The outer lab required dispatch to remain
blocked [before](s250before/events.jsonl), [during](s250during/events.jsonl)
and [after](s250after/events.jsonl) grant. All three passed with no
remaining children. Inner failures are intentional in these trials.
The [independent ownership regression](interruption-check.txt) passed
against these records. To run it in a disposable checkout use

```sh
sed -e 's@dec24/live-fence@dec24/source-period@' -e 's/interrupt497/s250/' \
  xtask/tests/live_fence.rs >xtask/tests/current_ownership.rs
cargo test --locked --offline -p xtask --test current_ownership independent_owner_start_and_grants
```

This evidence covers the QEMU ARM v7 workload profile on one test
host. Physical failure, cross-ISA migration and the other guest
profiles remain outside this result.
