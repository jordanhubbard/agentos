# Polling the paused receiver during invalid imports

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Build inputs](versions.txt) ·
[Previous volume checks](../import-volume/)

**Keep the default 250 µs sleep.** The bounded candidate made 56,411
immediate rereads. Only 20 of 93 structural refusals avoided sleeping.
Median time for the full probe interval rose from 282775 to 301574 µs.
One of six application receipts arrived within five seconds. All six
passed functional replay. In each late transfer, the deadline miss
exceeded the entire probe interval. Even removing that interval in
a fixed-timing calculation would leave those five late. This calculation
does not predict a different guest or controller schedule.

## What the controller checks

The [receiver VMM](../../../../platform/guest-vmm/guest_vmm.c) already
waits up to one emulated counter millisecond before yielding after a
rejection. The [host experiment](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
checks status again without sleeping for at most 1024 retries initiated
within the first host millisecond. After either limit it sleeps 250 µs
between reads as usual. An individual system call can take longer.
Only fenced v7 standby tests can select this option. Both modes keep
the 20 s per-state timeout, child checks, QMP stop and paused status
check. The controller changes guest memory only while stopped.

Each malformed CPU, interrupt, link, queue and frequency submission
must leave the poisoned volume sample cleared after rejection. This
excludes a stale or successful ID sample. A cleared slot cannot by
itself rule out a failed disk access. The earlier wrong-ID test and
the valid import still require actual instance reads and keep their
original wait policy. No change to guest, seL4 configuration, scheduling,
storage protocol, authority, activation or the workload.

Each reject_poll.samples row records immediate rereads, sleep count,
elapsed wait in µs and elapsed QMP stop plus pause verification in µs.
All times come from the guest controller's host monotonic clock. The
[reader](../../../../xtask/src/qualification/receiver_series/probes.rs)
checks the sample count against the queue probes, polling bounds, time
available for sleeps, sum of measured intervals, order of the bounding
markers and consistency with the guest result. Resource replay compares
the row with transfer.json. These checks assume trusted local records.
They do not prove scheduling fairness or authenticate the host.

## Measurements

[Bounded](candidate/series.json) ran before [control](control/series.json).
All transfers used the same runner digest
([bounded](candidate/runners.txt), [control](control/runners.txt))
and resource input hash 7291c337…. One Linux host ran seven KVM
management VMs and two Arm virt-10.2 TCG boards with one Cortex-A57
vCPU each, pinned to CPUs 8 and 10. The 512 MiB Buildroot guest used
live-100, held writes, drain retry and a seven-net20-guest36 receiver.
Host checks overlapped initial setup. Load and guest retries varied.
These runs do not establish a causal effect or physical performance.

Times in µs. First identifies the first authority withdrawn. Wait and
pause sum the 31 rejection samples per transfer. Probe includes both
and spans the wrong-ID marker to the frequency refusal marker. It also
includes descriptor edits, submissions, resume and logging. Submit
and receipt start at cut-loop entry.

| Mode | First | Rereads | Sleeps | Wait | Pause | Probe | Submit | Receipt |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Bounded | storage | 18593 | 712 | 244884 | 57570 | 337829 | 4306251 | 6184030 |
| Bounded | network | 17787 | 554 | 192184 | 48246 | 271643 | 4394996 | 5830890 |
| Bounded | storage | 20031 | 611 | 214093 | 57957 | 301574 | 3670762 | 4828684 |
| Control | storage | 0 | 640 | 202145 | 46176 | 276051 | 3926943 | 5526398 |
| Control | network | 0 | 656 | 204139 | 44104 | 282775 | 4286169 | 5993976 |
| Control | storage | 0 | 709 | 216751 | 50475 | 290341 | 4285408 | 5723536 |

Stop through dispatch upper bounds ranged from 2.434 to 2.820 s.
Submission to receipt took 1.158 to 1.878 s. The workload retains an
HTTP download and starts a separate TCP callback. The longest disk gap
was 5.637654368 s. All trials retained atomic readback and the independent
storage and network fencing checks. Both clock sample sets per transfer
reported zero backward steps.

## Reproduce

Use the [lab dependencies](../source-block50/#reproduce) and four-board
SDK with no other AOS settings. Both [bounded](candidate/log.gz) and
[control](control/log.gz) Make calls exited 2 on the application gate.
Both guardians reported zero children remaining and removed scratch
([bounded](candidate/result.json), [control](control/result.json)).

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
    export AOS_RECEIVER_CPU=1 AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
    export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_FP_SOURCE_PERIOD=live-100
    cargo xtask fetch-guest --profile buildroot.toml
    AOS_LIVE_REJECT_POLL=bounded timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
    timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"

In a fresh shell extract each archive. Resource command and step status
rows are omitted. [Bounded](candidate/offline.gz) and [control](control/offline.gz)
replay matched the original reports after jq formatting and reproduced
the deadline failures. The [prior series](legacy.gz) replayed unchanged.

    for mode in candidate control
    do
      d=$(mktemp -d)
      tar xzf "docs/qualification/dec27/reject-poll/$mode/receipts.tar.gz" -C "$d"
      p="$d/proof"
      FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
    done

Each negative starts from a separate bounded extraction. In the first
t1 reject_poll sample change [1024 to 1025](reread.gz), [61 to 99](sleep.gz)
or [18859 to 918859](span.gz) in guest/events.jsonl, guest/result.json
and transfer.json together. Preserve journal length by consuming one
trailing padding space in the last case. Separately substitute the
[entire control t2 pair](mix.gz). All four failed before producing a report.

[Rust](rust.gz), [host](host.gz) and [policy](policy.gz) checks passed.

    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 20-27 make GUEST_OS=none policy-check

The [full gate](gate.log.gz) passed 47 board checks outside the live
environment with `timeout -k 30 2000 taskset -c 0-15 make gate`.
It does not include the live application deadline.
