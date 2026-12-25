# Paired trace image identity · #492

For standalone Arm pressure runs the host stages private read-only copies of
loader.elf and agentos.img before starting the launch timer. QEMU receives
both private paths. The trace series parser binds both SHA-256 values to
the digest of the bounded log it analyzed, including on failed launches
where a complete header exists. Missing labels in earlier archives still
allow timing and authority analysis. All 30 receipts must agree for series
acceptance. A trusted build host and genuine logs are assumed. This guards
against mixed rebuilds across boots. It cannot authenticate the host, prove
that the two files were built together or exclude changes to QEMU itself.

Use the [qualification setup](../../trace-batch.md) on Linux with QEMU
10.2.1, Microkit SDK 0.8.0 and Rust 1.98.0. Run from the repository root
in separate workspaces with the same inputs. CPU ranges here describe
the test host. Adjust to the available cpuset on another host.

```
taskset -c 28-31 make test-trace-paired QEMU_TEST_TIMEOUT=300
taskset -c 28-31 make qualification-trace-paired
taskset -c 4-11 make test-host
taskset -c 4-11 cargo test --locked --offline -p xtask
taskset -c 20-27 make gate QEMU_TEST_TIMEOUT=300
```

For offline review, decompress the logs to a fresh directory and copy
the corresponding exit statuses. Expect Make to fail when costs miss.

```
archive=docs/qualification/dec24/trace-images/series
dir=$(mktemp -d)
for n in $(seq 1 30); do
    gzip -dc "$archive/$n.log.gz" >"$dir/$n.log"
    cp "$archive/$n.rc" "$dir/"
done
AOS_TRACE_REPLAY="$dir" make qualification-trace-paired
```

The pilot passed. [QEMU loader arguments](staged) read from procfs and
[independent sha256sum output](verified) agree with the launch receipt in
pilot.log.gz. The private directory disappeared on exit. The pilot
manifest predates two additional host tests. The subsequent series,
host tests and gate use the same source manifest. The [separate budget
experiment](../trace-funded/README.md) is excluded.

## Fresh series

[All 30 launches](series/images.json) matched the pilot. Of 30,
[28](series/timings.json) completed the protocol and verified scheduling
and [authority under pressure](series/authority.json). Direct publication
passed both costs in 15, batch in 21, combined in 20, all three in 11.
The [campaign failed](series/result.json). Keep #492 open.

|Boot|Generation|Ticks before batch|Batch with drain|Total at 62.5 MHz|
|---|---:|---:|---:|---:|
|14|34|6,342,169|56,255,946|1.00157 s|
|20|26|46,890,299|34,423,629|1.30102 s|

These are deadlines over the entire pair. The second miss already
spent about 750 ms before traced batch execution. Neither measurement
isolates the cause to a single IPC operation. Preserve the one-second
limit. The [offline replay](series/offline.json) matched after accounting
for the replay flag. Authority and image receipts matched byte for byte.

## Controls and regressions

For a separate parser control only, use the offline recipe above and
substitute control-14-1 and control-20-1 logs and rc files at indices
14 and 20. These two further standalone boots passed. The resulting
[control](control.json) reached the cost rejection with all 30 inputs
functional. This selection is ineligible as a campaign. In a fresh
copy each time, edit only the host trace-images-v1 line of 7.log.

|Control|Edit|Result|
|---|---|---|
|missing|Remove the line|Rejected|
|duplicate|Repeat the line|Rejected|
|loader|Replace 10d95273 with 20d95273|Rejected|
|image|Replace fad4f4ec with aad4f4ec|Rejected|

All four failed image consistency with unchanged timing reports
except log hashes. Each has a compressed image report and Make log.
Host checks passed. Rust tests passed 485 with 10 ignored. The ordinary
gate exited zero with 47 QEMU board passes and skipped the optional
RemoteOS SDL binary. That gate does not enforce the dedicated M3 series.
