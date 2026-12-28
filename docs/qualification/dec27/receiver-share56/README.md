# Live migration with one active receiver guest

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Acceptance criteria](criteria.txt) · [Build inputs](versions.txt)

**The deadline remains open.** Two of three transfers met the strict
five-second cut-loop-to-application limit with the 56% primary share.
None did with 36%. All six passed functional replay, including source
withdrawal, destination grant and withdrawal, duplicate denial, disk,
clock and TCP checks. Both series failed the application gate.

## Contract

The [previous experiment](../reject-poll/) left substantial time between
submission and the callback. With one active guest we can test a larger
CPU reservation without increasing the sum of both guest shares.
Select seven-net20-guest56 only in the single-active-guest QEMU lab.
It reduces the secondary reservation from 25% to 5%. Never use it to
accept a second guest needing the former share. The operator owns that
decision. The lab has no dynamic admission or budget lending.

[Root and manager](../../../../kernel/agentos-root-task/include/contracts/guest_scheduling_caps.h)
select 5600/10000 and 5000/100000 µs. The primary monitor keeps
1000/10000 and both network services keep 600/20000. No priority,
capability, source, disk, workload or deadline changes. The
[builder](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
and [replay](../../../../xtask/src/qualification/receiver_series.rs)
check the schedule from both objects and both ELFs against the
selected profile and check serial configuration. This trusts the host
and build tools. No secondary guest performance, bare-metal isolation
or worst-case timing claim follows.

## Results

One host ran seven KVM management VMs and two QEMU virt-10.2 Arm
boards with one TCG Cortex-A57 vCPU each pinned to CPUs 8 and 10.
The live-100 source carried the 512 MiB Buildroot workload. The
[candidate](candidate/series.json) ran before the
[control](control/series.json). Both used runner a2872464 and
resource inputs 7291c337. Host checks overlapped initial setup.
All times below are milliseconds rounded to three decimals.
The disk column is the maximum disk visibility gap, a separate measure.

| Primary | First withdrawal | Cut to submit | Submit to callback | Total | Disk gap |
|---|---|---:|---:|---:|---:|
| 56% | storage | 4419.130 | 659.157 | 5078.287 | 5090.893 |
| 56% | network | 3988.317 | 670.886 | 4659.203 | 4647.835 |
| 56% | storage | 3579.534 | 674.461 | 4253.995 | 4504.140 |
| 36% | storage | 4751.611 | 1253.863 | 6005.474 | 6108.405 |
| 36% | network | 6587.576 | 1710.327 | 8297.903 | 6981.747 |
| 36% | storage | 4731.562 | 1336.411 | 6067.973 | 6662.576 |

Median submission-to-callback time fell by 665.525 ms. The interval
between download FIN and callback SYN accounted for much of the
difference (median 132.577 versus 665.769 ms). Host vCPU thread CPU
time in the entire tail also varied (384–420 versus 529–697 ms).
With sequential runs, variable host load and guest retries, these
measurements cannot attribute the difference solely to scheduling.
Even the shortest candidate tail would miss with the slowest candidate
submission. Keep the split experimental and investigate the earlier
cut stages before changing default admission.

## Reproduce

Use the [lab dependencies](../source-block50/#reproduce), four-board
SDK and a clean AOS environment. Both series returned Make status 2.
Both guardians removed scratch with no children left
([candidate](candidate/result.json), [control](control/result.json)).

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
    export AOS_RECEIVER_CPU=1 AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
    export AOS_FP_SOURCE_PERIOD=live-100
    cargo xtask fetch-guest --profile buildroot.toml
    AOS_LIVE_PERIOD=seven-net20-guest56 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
    AOS_LIVE_PERIOD=seven-net20-guest36 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"

Replay in a fresh shell. The archives omit resource command and step
status events. Both [candidate](candidate/offline.gz) and
[control](control/offline.gz) reproduced their original JSON after jq
formatting and failed the deadline. The [previous control](legacy.gz)
also replayed unchanged.

    for mode in candidate control
    do
      d=$(mktemp -d)
      tar xzf "docs/qualification/dec27/receiver-share56/$mode/receipts.tar.gz" -C "$d"
      p="$d/proof"
      FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
    done

Each negative starts with a separate candidate extraction. In t1/guest
change the little-endian u32 at offset 4 of [rt_main.o.schedule](root.gz)
to 3600, offset 12 of [vm_manager.elf.schedule](manager.gz) to 25000,
or change secondary 5000 to 5001 in [target.serial](serial.gz).
Separately replace the [whole t2 pair](mixed.gz) with control t2.
All four failed before generating a series report.

[Rust](unit.gz) passed 679 tests with 68 ignored.
[Host](host.gz) and [policy](policy.gz) passed.

    cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 20-27 make GUEST_OS=none policy-check

The [regression gate](gate.log.gz) passed outside the live environment
with 47 QEMU launches. It excludes the separate live application gate.

    timeout -k 30 2000 taskset -c 0-15 make gate
