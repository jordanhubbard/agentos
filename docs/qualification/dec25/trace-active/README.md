# Arm serial post-return limits and active scheduling contexts

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492)
remains open. No guest, authority or scheduling change is enabled.
The new host report identifies which failures a faster direct publisher
could possibly fix with the recorded IPC and batch durations held fixed.

## Minimum savings

Run from a configured checkout with the updated xtask. The replay
command exits 2 for both archived campaigns because they missed deadlines.

    for name in trace-intervals trace-status-reply
    do
        p=docs/qualification/dec25/$name/series
        export AOS_TRACE_REPLAY=$(mktemp -d)
        for i in $(seq 1 30)
        do
            gzip -dc "$p/$i.log.gz" >"$AOS_TRACE_REPLAY/$i.log"
            cp "$p/$i.rc" "$AOS_TRACE_REPLAY/"
        done
        make qualification-trace-paired
    done
    unset AOS_TRACE_REPLAY

Read post-return.json in the printed evidence directory alongside
timings.json. A null post_return means no complete usable IPC series.
A null field inside a populated result means that scope cannot pass
under the model. Zero means no savings needed.

For each traced direct observation, subtract up to K ticks, stopping
at the observed checked STATUS return. Keep the plain durations and
both batches intact. Add batch ticks by generation before sorting the
combined durations. The [reader](../../../../xtask/src/qualification/trace_post.rs)
finds the smallest integer K for the direct and combined scopes using
the actual strict rate and p99 checks. Every adjusted duration is
nonincreasing in K. The larger required cut suffices for both scopes,
and all_ticks additionally requires an actual batch pass. This is an
optimistic limit. It even allows removal of mandatory validation time.
It cannot predict changed scheduling and has no effect on qualification.

Of [24 complete launches](trace-intervals.json), 12 already met direct
costs and five more could meet them under the model. Only boot 22
could join the seven full passes. It would require nine ticks
(144 ns at 62.5 MHz) off each traced direct call with sufficient
post-return work. The other 16 complete boots cannot pass all costs
even at the IPC floor. Six incomplete boots get no estimate. All
[30 historical launches](trace-status-reply.json) lack usable full
interval series. Both replays retained their original timings reports
apart from the replay flag and reproduced all existing auxiliary
reports byte for byte.

## Scheduling experiment

Use disposable copies of 15baf087 with QEMU 10.2.1 and Microkit
2.3.1-agentos-e60776ac-cr2. One Arm virt TCG vCPU. Keep active service
contexts, 2 ms per 50 ms each, maximum extra refills and the ordinary
pressure workload. For each of three rounds run masks 0, 2, 3 and 7
in order. Zero is unchanged. For each other mask apply only its
maskN.patch.gz using gzip -dc and patch -p1. Bits 1, 2 and 4 select
the requester, PL011 and collector respectively for the seL4 sporadic
flag. Require a post-bind lab receipt for changed images. This marker
also excludes them from ordinary qualification.

    timeout -k 15 540 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

|Mask|Completed rounds|Failed deadline in generations, by round|
|---|---|---|
|0|1 and 2|– / – / 14|
|2|1|– / 32 / 72|
|3|none|1 / 10 / 1|
|7|none|6 / 22 / 4|

All nine failures were already beyond one second before final
notification. Failed launches lack the final root receipt and supply
no cost sample. The control also failed, so this comparison on a
shared machine cannot establish that changing flags caused a timeout.

For the completed boots, each cell shows median rate loss / p99
increase in percent. Strict limits are below 5 / 10. No row passed
every cost. The traced batch median varied from 51.08 to 249.32 ms.

|Mask and round|Direct|Batch|Combined|
|---|---:|---:|---:|
|0-1|-4.22 / -6.79|27.53 / 9.61|26.27 / -0.85|
|0-2|3.60 / 1.79|19.16 / 11.05|19.27 / 11.04|
|2-1|14.47 / 827.22|0.99 / 15.62|0.63 / 15.69|

For separate confirmation repeat the changed masks on CPUs 0,2,4,6.
All three ref boots emitted the expected lab marker once. Each matched
the loader and image digest from all three original rounds for its mask.
None met all limits. These separate successes cannot supply missing
markers for timed-out boots.

|Mask|Direct|Batch|Combined|
|---|---:|---:|---:|
|2|27.46 / -1.22|-85.80 / 48.98|-88.38 / 68.50|
|3|-30.22 / 11.73|2.68 / 2.96|3.83 / 2.98|
|7|-10.98 / -3.45|50.35 / -0.61|62.08 / -0.65|

The only integrated code change is host analysis. cargo fmt --check
-p xtask, cargo test --locked --offline -p xtask (559 passed, 15 ignored)
and make test-host passed. The unit checks compare minimum savings to
exhaustive integer cuts and exercise paired outliers, impossible floors
and unchanged batch failures. No new OS gate claim.
