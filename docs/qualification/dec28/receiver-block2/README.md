# Fenced live migration with larger receiver block reservations

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Versions and hashes](versions.txt) ·
[Trust boundaries](../../../TCB.md) · [Prior source experiment](../source-share45/)

**One candidate series passed the complete QEMU timing and replay gate.**
All three application receipts arrived in under five seconds, both
withdrawal orders ran, and the third transfer exercised two shortened
context retries. The smallest margin was 12.352 ms. The matched control
missed two deadlines. Neither profile provides a worst-case bound.

## Operating envelope

A single Linux host ran seven KVM management VMs and two QEMU 10.2.1
virt-10.2 Arm boards, each with a Cortex-A57 TCG vCPU and 2 GiB RAM.
Source and receiver vCPU threads used CPUs 8 and 10. Both series used
the same runner 9ecdcd8f, resource inputs 7291c337 and live-100-share45
source with the 512 MiB Buildroot workload. The candidate ran first.
Host checks overlapped setup. Load and retry counts varied between boots.

Only use seven-net20-guest56-blk2 in the single-active-guest lab.
The [root task](../../../../kernel/agentos-root-task/src/main.c) reserves
2 ms per 100 ms for each of virtio_blk, blk_virt and block_pd. The
control gives each 1 ms. Both keep 5.6 ms per 10 ms for the primary
guest, 1 ms per 10 ms for its monitor and 0.6 ms per 20 ms for each
network service. The [guest scheduling contract](../../../../kernel/agentos-root-task/include/contracts/guest_scheduling_caps.h)
reduces the secondary reservation from 5 to 2 ms per 100 ms. Guests,
network and block services still sum to 70% nominally, excluding other
services and monitors. No runtime admission guard checks the second
slot. Keep the default profile unchanged.

The [import checker](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
checks the three service names and reservations in root serial output.
The root and manager object and executable records cover guest schedules.
These checks trust the controller and binaries. They cannot establish
CPU time actually delivered. The [VMM](../../../../platform/guest-vmm/guest_vmm.c)
still reads the volume ID through the block queues on the invalid and
valid imports. No change to capabilities, guest, workload, storage
protocol, fault probes or deadline.

## Observations

All times are milliseconds. Read uses the emulated 62.5 MHz counter
for the wrong-volume read, including service wait. Reject measures
host time from verified import buffers through wrong-volume refusal.
Stop bounds the final suspension request through dispatch. Disk is
the largest observed disk visibility gap. Callback starts at cut-loop
entry. Transfer starts at the copy marker and ends at callback. The
intervals overlap and the two clocks are independent.

| Receiver | First withdrawal | Read | Reject | Stop | Disk | Callback | Transfer |
|---|---|---:|---:|---:|---:|---:|---:|
| Candidate | storage | 11.222 | 24.203 | 2771.165 | 4654.596 | 4574.168 | 23725.594 |
| Candidate | network | 9.897 | 33.678 | 2778.670 | 4861.052 | 4276.680 | 22091.148 |
| Candidate | storage | 12.446 | 35.605 | 2552.832 | 4332.822 | 4987.648 | 24074.489 |
| Control | storage | 355.929 | 393.459 | 3007.137 | 5070.060 | 5421.752 | 23940.840 |
| Control | network | 573.234 | 600.509 | 3209.614 | 4661.427 | 5520.834 | 24305.665 |
| Control | storage | 170.538 | 194.886 | 2760.394 | 4675.435 | 4602.501 | 23509.540 |

The median rejection interval fell from 393.459 to 33.678 ms. The
third candidate callback still arrived later than the third control.
The six sequential runs do not isolate a causal effect or establish
stability. Candidate times including setup ranged from 54.452 to
56.851 seconds. The 60 s transfer gate excludes setup.

Both [candidate](candidate/series.json) and [control](control/series.json)
passed functional replay. Each transfer drained a held write and
retained disk, guest clock and TCP evidence. No guest clock sample
went backwards. The [resource verifier](../../../../xtask/src/qualification/receiver_series/fence.rs)
checks both grants, stale and duplicate refusals, source and destination
withdrawal and disk readback. The [series verifier](../../../../xtask/src/qualification/receiver_series.rs)
checks clock logs, network continuity, retry coverage, both strict
five-second limits and the transfer limit. This is planned guest
handoff within one trusted lab. It establishes no physical performance,
cross-ISA migration, fault tolerance or general guest compatibility.

## Reproduce

Use the [lab dependencies](../../dec27/source-block50/#reproduce),
four-board SDK and a clean AOS environment. Run each command separately.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
    export AOS_RECEIVER_CPU=1 AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
    export AOS_FP_SOURCE_PERIOD=live-100-share45
    cargo xtask fetch-guest --profile buildroot.toml
    AOS_LIVE_PERIOD=seven-net20-guest56-blk2 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
    AOS_LIVE_PERIOD=seven-net20-guest56 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"

The [candidate](candidate/result.json) returned Make status 0 and
the [control](control/result.json) returned 2 on the application gate.
Both guardians removed scratch and reported zero remaining children.

Replay from a fresh shell. Resource command and step status events
are omitted. The extracted [candidate](candidate/archive.gz) passed
and [control](control/archive.gz) failed on the same deadline. Both
matched their original JSON after jq formatting. The [previous repeat](legacy.gz)
also reproduced its original miss.

    for mode in candidate control
    do
      d=$(mktemp -d)
      tar xzf "docs/qualification/dec28/receiver-block2/$mode/receipts.tar.gz" -C "$d"
      p="$d/proof"
      FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
    done

Each negative uses a fresh candidate extraction. In t1/guest change the
little-endian u32 at offset 4 of [rt_main.o.schedule](root.gz) to 3600
or offset 12 of [vm_manager.elf.schedule](manager.gz) to 25000.
In target.serial change [secondary 2000 to 2001](serial.gz) or lower
2000/100000 to 1000/100000 separately for [block_pd](block_pd.gz),
[blk_virt](blk_virt.gz) and [virtio_blk](virtio_blk.gz). Finally replace
the entire [t2 pair](mixed.gz) with control t2. All seven failed
before generating a report.

[Rust](unit.gz) passed 679 tests with 68 ignored. [Host](host.gz)
and [policy](policy.gz) passed.

    cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 20-27 make GUEST_OS=none policy-check

The [regression gate](gate.log.gz) passed 47 QEMU board checks
outside the live environment. It excludes the separate live gate.

    timeout -k 30 2000 taskset -c 0-15 make gate
