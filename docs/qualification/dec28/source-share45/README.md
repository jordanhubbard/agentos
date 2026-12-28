# Source reservations during a single-guest live handoff

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Repeat criteria](repeat-criteria.txt) ·
[Build inputs](versions.txt) · [Trust boundaries](../../../TCB.md)

**The deadline gate remains open.** Five of six candidate callbacks and
one of three controls arrived within five seconds. All nine transfers
passed functional replay, including source and destination withdrawal,
exclusive grants, duplicate denial, disk, clock and TCP checks. The
guest reported no backward clock samples. Each series failed one
mandatory check.

| Series in execution order | Callbacks under 5 s | Shortened retries | Failed check |
|---|---:|---:|---|
| [45% source](candidate/series.json) | 3/3 | 0 | Retry coverage |
| [25% control](control/series.json) | 1/3 | 8 | Application deadline |
| [45% repeat](repeat/series.json) | 2/3 | 4 | Application deadline |

The first candidate always succeeded on the first attempt after the
held write drained. This left the shortened retry path untested.
The repeat used identical parameters and fresh boots. The verifier
requires coverage and all three deadlines in the same series.

## Configuration

The [previous receiver experiment](../../dec27/receiver-share56/)
spent 435–462 ms polling for the held source write to drain. This
experiment holds that receiver fixed and changes the source guest
shares from 25/25 to 45/5 ms per 100 ms. Both source builds retain
56 extra guest refills, priority 150, unchanged monitor reservations
and 1 ms per 100 ms for each of three block services. Only select
live-100-share45 for a QEMU export lab with a single active guest.
No scheduler admission check protects a second guest's prior share.

[Root and VM manager](../../../../kernel/agentos-root-task/include/contracts/guest_scheduling_caps.h)
use the same guest budget selection. The [controller](../../../../xtask/src/qualification/handoff/checkpoint.rs)
and [replay](../../../../xtask/src/qualification/receiver_series.rs)
require matching guest budgets from both source objects and ELFs,
the serial profile and the three service bindings. No change to
authority, storage protocol, source workload, retry policy or clocks.

One host ran seven KVM management VMs and two Arm virt-10.2 TCG boards,
one Cortex-A57 vCPU each pinned to CPUs 8 and 10. All runs used the
512 MiB Buildroot guest, receiver seven-net20-guest56, runner 0644d340
and resource inputs 7291c337. Host tests overlapped initial setup.
Sequential runs on a shared host with different retry counts cannot
establish a causal speedup or a worst-case bound.

## Timing in milliseconds

Hold measures the guest controller journal interval from context-backoff
to source-write-held. Drain measures poll time. Submit and callback
are cumulative from cut-loop entry. Stop is the upper bound from the
final suspension request through dispatch. The last column reports
the maximum disk visibility gap. These intervals overlap.

| Series | First withdrawal | Hold | Drain | Submit | Callback | Stop | Disk gap |
|---|---|---:|---:|---:|---:|---:|---:|
| Candidate | storage | 589.782 | 409.316 | 3575.703 | 4381.391 | 2520.101 | 4654.475 |
| Candidate | network | 670.853 | 457.785 | 3857.268 | 4759.618 | 2693.201 | 4631.053 |
| Candidate | storage | 814.519 | 445.770 | 4174.165 | 4944.732 | 2864.414 | 4794.483 |
| Control | storage | 811.688 | 459.052 | 5625.126 | 6435.892 | 3084.062 | 5183.834 |
| Control | network | 1193.950 | 528.568 | 5272.321 | 6210.802 | 2834.409 | 4874.368 |
| Control | storage | 934.272 | 553.375 | 4157.238 | 4936.816 | 2631.797 | 4668.134 |
| Repeat | storage | 862.923 | 354.555 | 3964.925 | 4679.834 | 2700.906 | 4592.564 |
| Repeat | network | 593.424 | 457.465 | 3913.483 | 4680.216 | 2650.672 | 4766.820 |
| Repeat | storage | 891.335 | 450.049 | 4781.708 | 5729.607 | 3194.515 | 5101.881 |

The last repeat spent 707.576 ms between buffer verification and
wrong-volume rejection. Its [volume read](../../dec27/import-volume/)
took 42108734 ticks at 62500000 Hz (674 ms of emulated time).
The earlier repeat host intervals were 184.655 and 124.139 ms.
The 729.607 ms miss exceeds the entire rejection interval. A faster
read alone would leave a miss if all other times stayed fixed.
Keep all rejection probes and investigate block service latency
alongside the time to observe a held write.

## Reproduce

Use the [lab dependencies](../../dec27/source-block50/#reproduce) and
four-board SDK with no other AOS settings. Run each command separately.
All series returned Make status 2 and removed scratch with no children
remaining ([first](candidate/result.json), [control](control/result.json),
[repeat](repeat/result.json)).

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
    export AOS_RECEIVER_CPU=1 AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
    export AOS_LIVE_PERIOD=seven-net20-guest56
    cargo xtask fetch-guest --profile buildroot.toml
    AOS_FP_SOURCE_PERIOD=live-100-share45 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
    AOS_FP_SOURCE_PERIOD=live-100-refill timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
    AOS_FP_SOURCE_PERIOD=live-100-share45 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"

Replay in a fresh shell. Archives omit resource command and step status
rows. The [first](candidate/offline.gz), [control](control/offline.gz)
and [repeat](repeat/offline.gz) reports matched the original JSON after
jq formatting and reproduced their failures. The [prior receiver](legacy.gz)
report also replayed unchanged.

    for mode in candidate control repeat
    do
      d=$(mktemp -d)
      tar xzf "docs/qualification/dec28/source-share45/$mode/receipts.tar.gz" -C "$d"
      p="$d/proof"
      FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
    done

For each negative extract candidate anew. In t1/guest set the little-endian
u32 at offset 4 of [source-rt_main.o.schedule](root.gz) or offset 12 of
[source-vm_manager.elf.schedule](manager.gz) to 25000. Separately change
secondary 5000 to 5001 in [source.serial](serial.gz), or replace the
[whole t2 pair](mixed.gz) with control t2. All four failed before
producing a report.

[Rust](unit.gz) passed 679 tests with 68 ignored. [Host](host.gz) and
[policy](policy.gz) passed. The host tests exercise manager configuration
for both client slots using scheduling stubs. They cannot prove runtime
temporal isolation.

    cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 20-27 make GUEST_OS=none policy-check

The separate [regression gate](gate.log.gz) passed all 47 QEMU board
checks outside the live environment. It excludes the application gate.

    timeout -k 30 2000 taskset -c 0-15 make gate
