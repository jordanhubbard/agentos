# Concurrent standby checks in fenced live migration

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Acquisition versions and digests](versions.txt) ·
[Control](control/series.json) · [Candidate](candidate/series.json)

All six application replies missed the exclusive five-second limit.
The [importer](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
can now hash the prepared agentOS image while the controller checks
the paused standby disk. The worker only reads the image. The controller
keeps QMP, NIC and provider access. Both checks must succeed before
the controller rechecks the attachment and idle NIC and starts writing
the private disk. This applies to the original standby with a verified
RAM seed and live remote lanes. The sequential path remains the default.

The controller logs the image pin and both durations. The guest receipt
carries the durations and mode. Replay checks both records, execution
order and the resource controller's independent copy of the report.
Historical series with neither record keep their original coverage.
These records assume trusted controllers, storage and logs.

## One shared Linux host

Seven KVM management VMs coordinated two AArch64 virt-10.2 TCG boards,
each with one Cortex-A57 and 2 GiB. The 512 MiB Buildroot workload
kept its page pressure, pending journal write, TCP download, checksum
and callback. All six transfers used the same source and receiver image
hashes, probe, worker, management input manifest, reservations and CPUs
0–15. CPU sets were shared. The controls ran first. Host tests used
CPUs 16–25 during part of the first setup. These observations cannot
isolate host load or establish physical migration performance.

Times are µs. The standby interval is inside cut to submit. Overlap
is a lower bound from the sum of both inner intervals less the outer
interval and one µs for rounding. The last four intervals sum to the
application time.

|Mode and first withdrawal|Standby|Overlap|Cut to submit|Submit to FIN|FIN to SYN|SYN to callback|Application|
|---|---:|---:|---:|---:|---:|---:|---:|
|Sequential storage 1|68516|0|4899923|534560|1368459|279671|7082613|
|Sequential network|65729|0|3980053|741383|713715|243573|5678724|
|Sequential storage 2|69108|0|4993128|553667|735701|241474|6523970|
|Concurrent storage 1|49236|42992|4495532|564475|680332|266267|6006606|
|Concurrent network|35945|29169|4415289|529213|1363824|179637|6487963|
|Concurrent storage 2|36703|29671|4071844|425157|861746|202371|5561118|

The median standby interval fell from 68516 to 36703 µs. The smallest
application miss was 561118 µs. Even removing the entire standby
interval with other times fixed would leave all six late. The network
pair took longer end to end despite the shorter check. FIN to SYN
includes guest checksum work and scheduling. Its range was 680332 to
1368459 µs. The interval from the held write to the accepted source
IRQ also varied from 669366 to 999224 µs. Neither measures CPU time.

Both series passed functional replay including ownership, duplicate
denial, revocations, disk integrity and TCP checks. The largest final
stop through dispatch upper bound was 3322057 µs. Transfers took
26.291–30.500 s excluding setup. Maximum clock and disk record gaps
were 3.602 and 7.003 s respectively, with zero backwards clock samples.
All guest and management guardians reported scratch removed and zero
remaining children. The campaigns and both offline replays returned
Make status 2 on the application deadline.

## Reproduce

Follow the [lab prerequisites](../live-budget/#reproduce) on a disposable
host. Start without other AOS overrides. Run sequentially, saving the
reported evidence directory for each command.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
cargo xtask fetch-guest --profile buildroot.toml
timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
AOS_LIVE_PARALLEL_IMAGE=1 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

The archives retain the selected records for replay. Outer administrative
commands are excluded. Run this loop from the repository root.

```sh
for mode in control candidate
do
  d=$(mktemp -d)
  tar -xzf "docs/qualification/dec26/live-image/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
done
```

Both offline JSON reports matched acquisition byte for byte.
[Control acquisition](control/acquired.log.gz) · [Control replay](control/offline.log.gz) ·
[Candidate acquisition](candidate/acquired.log.gz) · [Candidate replay](candidate/offline.log.gz).
Replay rejected a [changed pin](pin.log.gz), [mode edit](mode.log.gz),
[missing event](missing.log.gz) and [mixed series](mixed.log.gz).
These were local receipt mutations. No hardware or OS gate was run
for this host controller change.

The [first regression assertion](replay-test.log.gz) confused the
passing stop and total transfer flag with the failing callback flag.
The corrected test asserts both, replays all six archived trials,
checks the saved rows and rejects a mixed series and an altered mode.
This test was added after acquisition. The measured executable and
source hashes in versions.txt describe the build before this test.

* [cargo test --locked --offline -p xtask](all.log.gz) passed 622 tests with 33 ignored.
* [make test-host](host.log.gz) passed with the [pinned SDL binary](../cm5-join/remoteos-sdl.digest).
* [make GUEST_OS=none policy-check](policy.log.gz) and [historical net36 replay](net36.log.gz) passed.
