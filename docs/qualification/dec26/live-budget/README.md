# Receiver affinity and the application deadline

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Inputs](versions.txt) · [Host CPUs](cpus.txt) ·
[Prior misses](../replica-stall/) · [Series result](series.json)

One Linux host ran seven management VMs under KVM and two single-vCPU
Cortex-A57 virt-10.2 boards under TCG. A 512 MiB Buildroot guest moved
between the boards. The storage-first control allowed CPUs 0–15. The
series allowed one logical CPU per physical core in the same set.
This restricts the whole lab. It reserves no cores. Keep the current
defaults. All four transfers missed the five-second application limit.

|First withdrawal|Dispatch ms|Final stop through dispatch upper bound µs|Application µs|Transfer µs|Largest disk record gap ms|
|---|---:|---:|---:|---:|---:|
|Control storage|4287|3141576|5300931|27983465|5469.790|
|1 storage|4040|2870847|5999505|27866625|7945.933|
|2 network|3450|2436822|6134553|29056492|6702.274|
|3 storage|4548|2958302|6635025|27888944|6633.455|

The [replay](replay.json) verifies both withdrawals, unique instances,
retry coverage, the pending journal write, ownership, retained TCP,
duplicate refusal, destination grant and revocation. No clock sample
went backwards. The largest sample gap was 2.635 s. All stop and
60-second transfer checks passed. Every guardian removed scratch with
zero children left. These are observations on one shared test host.

## Reading the timing report

The [reader](../../../../xtask/src/qualification/receiver_series.rs)
compares the independently saved transfer before adding series fields.
The [fenced report](../../../../xtask/src/qualification/receiver_series/fence.rs)
partitions application time into four consecutive intervals in µs.
The first starts before waiting for the held write and includes retries.
Submission follows dispatch. FIN ends the download and SYN starts a
separate callback connection as observed at the relay. Margin is the
exclusive deadline less elapsed time. Zero fails.

|Trial|Cut to submit|Submit to FIN|FIN to SYN|SYN to receipt|Margin|
|---|---:|---:|---:|---:|---:|
|1|4041396|357892|1390022|210195|-999505|
|2|3451932|684531|1761892|236198|-1134553|
|3|4550139|612760|1245548|226578|-1635025|

Trial 3 had already missed by FIN. The control missed despite a
331873 µs FIN to SYN interval. No single gap explains every miss.
The trials cannot attribute delays to individual guest threads or
establish a causal SMT effect. Physical migration remains untested.

## Reproduce

Use the [lab prerequisites](../../dec24/live-fence/README.md#reproduce)
and [storage setup](../replica-stall/). For the timed runs use the
commit and lock digest in versions.txt. Clear other AOS overrides.
Use matching CPU topology. The series takes about 17 minutes here.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
cargo xtask fetch-guest --profile buildroot.toml
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence
timeout -k 20 3400 taskset -c 0,2,4,6,8,10,12,14 make qualification-live-fence-series
```

Both Make invocations exited 2. Use this revision for offline replay.
The [archive](receipts.tar.gz) includes the guest event reservations,
serial output, CPU samples and required provider and console records.
Management command records are omitted. The checker trusts these
local records. It compares startup masks only. It cannot establish
continued affinity or exclusive use.

```sh
out=$(mktemp -d)
tar -xzf docs/qualification/dec26/live-budget/receipts.tar.gz -C "$out"
p="$out/proof"
FENCE_PAIRS="$p/trial1 $p/trial1/guest $p/trial2 $p/trial2/guest $p/trial3 $p/trial3/guest" make GUEST_OS=none qualification-check-live-fence
FENCE_PAIRS="$p/control $p/control/guest $p/trial1 $p/trial1/guest $p/trial2 $p/trial2/guest" make GUEST_OS=none qualification-check-live-fence
make GUEST_OS=none qualification-check-live-net36
cargo test --locked --offline -p xtask --lib --test live_migration
make test-host policy-check
```

The first replay reproduced the application failure and the archived
report byte for byte. The second previously reported a functional
series before failing on time. It now fails on mixed affinity before
printing a series. The archived guest36 success still passes.
[Checks](checks.txt) include the workspace formatting failure in
unchanged files. Both edited Rust files passed rustfmt. No OS code
changed and no new OS gate claim follows.
