# Source block service periods during live handoff

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Build inputs](versions.txt) · [CPU topology](cpus.txt)

**The five-second application gate remains open.** Each series passed
functional replay and one deadline out of three. The median drain poll
fell from 456822 to 416700 µs with the shorter period. Time to observe
the held write was almost unchanged at the median (902680 versus
903768 µs). The last storage-first transfer was more than a second
slower with live-50. Keep the existing default.

## Experiment

The [build](../../../../kernel/agentos-root-task/Makefile) selects
a 50 ms source period only in the Arm export lab. The
[root task](../../../../kernel/agentos-root-task/src/main.c) reserves
500 µs per period for each of block_pd, virtio_blk and blk_virt. Each
keeps its 1% share. [Launch](../../../../xtask/src/qualification/handoff/checkpoint.rs)
and [replay](../../../../xtask/src/qualification/receiver_series.rs)
require three matching root serial records. See [trust boundaries](../../../TCB.md).
The guest and monitor reservations and the destination image profile
remain unchanged. No change to storage acknowledgements, workload,
negative import probes or the application deadline.

The [candidate](candidate/series.json) ran first, followed by the
[control](control/series.json). All six used resource input hash
7291c337… and controller c11f44c3… on both sides
([candidate](candidate/runners.txt), [control](control/runners.txt)).
One Linux host ran seven x86 KVM management VMs and two Arm virt-10.2
boards under TCG. Each Arm board had one Cortex-A57 vCPU. The 512 MiB
Buildroot guest ran with a held journal write and the seven-net20-guest36
receiver. Host load and retry counts varied. These sequential trials
cannot isolate a causal effect or establish physical performance.

## Times in microseconds

Hold measures context-backoff to source-write-held. Drain reports the
retry polling interval. Stop is the accepted request through dispatch
upper bound. Submit and receipt start at cut-loop entry. These intervals
overlap. The withdrawal column identifies the first resource fenced.

| Source | Withdrawal | Hold | Drain | Attempts | Stop | Submit | Receipt |
|---|---|---:|---:|---:|---:|---:|---:|
| 50 ms | storage | 599938 | 357210 | 5 | 2128547 | 3346401 | 4485480 |
| 50 ms | network | 903768 | 464891 | 2 | 2577868 | 3985848 | 5268175 |
| 50 ms | storage | 932995 | 416700 | 3 | 3399118 | 4836092 | 6000565 |
| 100 ms | storage | 691470 | 456822 | 4 | 2948486 | 4277608 | 5378828 |
| 100 ms | network | 912990 | 451424 | 2 | 2743437 | 4151187 | 5436377 |
| 100 ms | storage | 902680 | 459181 | 4 | 2399357 | 3937449 | 4952769 |

The third pair differed by 465405 µs just between import buffer
verification and wrong-volume rejection, and by 252242 µs in the
dispatch stage. The longer delays occurred after the source was reaped.
All six receipts followed submission by over one second. Both series
retained storage and network authority checks, atomic readback and
clock sampling. No backward clock steps were recorded. The longest
observed disk gap was 6.101833777 s. The workload retains an HTTP
download and uses a separate TCP callback. This does not establish
uninterrupted service or arbitrary connection survival.

## Reproduce

Use the [management lab](../../dec24/remote-fence/#reproduce),
[storage dependencies](../../dec26/replica-stall/) and four-board
SDK with a cached Buildroot profile. The [first setup](setup/transfer-1.log)
failed before launch because the compiler could not find nbdkit-plugin.h.
The [guardian](setup/result.json) reported a missing child path. For
privately extracted nbdkit 1.46.2 and libnbd 1.24.2 development and
runtime packages, put their usr/bin on PATH, usr/include on CPATH and
usr/lib/x86_64-linux-gnu on LIBRARY_PATH and LD_LIBRARY_PATH. Start
with no additional AOS overrides.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
    export AOS_RECEIVER_CPU=1 AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
    export AOS_LIVE_PERIOD=seven-net20-guest36
    cargo xtask fetch-guest --profile buildroot.toml
    AOS_FP_SOURCE_PERIOD=live-50 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
    AOS_FP_SOURCE_PERIOD=live-100 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"

[Candidate](candidate/log.gz) and [control](control/log.gz) returned
Make status 2. Both [guardians](candidate/result.json) reported
[zero remaining children](control/result.json) and removed scratch.
In a fresh shell replay each archive. Resource command and step status
records are omitted. The checker trusts the local evidence directory.

    for mode in candidate control
    do
      d=$(mktemp -d)
      tar xzf "docs/qualification/dec27/source-block50/$mode/receipts.tar.gz" -C "$d"
      p="$d/proof"
      FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
    done

[Candidate](candidate/offline.gz) and [control](control/offline.gz)
offline reports matched their originals after jq formatting and repeated
the deadline failures. On fresh extractions replace 500/50000 by
1000/100000 in just the t1/guest/source.serial line for
[block_pd](block_pd.gz), [virtio_blk](virtio_blk.gz) or
[blk_virt](blk_virt.gz). Each wrong reservation was rejected.
Substituting the complete control t2 pair [failed image matching](mix.gz).

[Rust](rust.gz) passed with cargo test --locked --offline -p xtask.
[Policy](policy.gz) passed with make GUEST_OS=none policy-check.
[The full local gate](gate.log.gz) passed test-host and 47 QEMU board
checks with the live overrides unset. Reproduce with
`timeout -k 30 2000 taskset -c 0-15 make gate`. The live application
deadline is a separate check and remains unmet.
