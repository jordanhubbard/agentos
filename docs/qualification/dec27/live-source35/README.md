# Source CPU allocation and the live application deadline

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Toolchain and hashes](versions.txt) ·
[Trust model](../../../TCB.md)

**Keep the existing default.** Both series passed functional replay.
All six application receipts missed the five-second deadline. Median
receipt time was 5.988479 s with the new split and 6.263573 s with
equal shares. Median wait to observe a held write increased from
963807 to 973826 µs. The split was slower on the third pair. The
sequential runs on a shared host and different retry counts do not
establish that the CPU allocation caused the timing differences.

## Scope

[Prior runs](../live-election-contact/) spent 440–1175 ms between the
backoff marker and the held source write. The [optional build](../../../../kernel/agentos-root-task/Makefile)
gives the primary guest 35 ms and its monitor 15 ms every 100 ms
during the QEMU Arm v7 source test. The [control](../source-refills/)
gives each 25 ms. Both use 56 extra guest refills, guest priority 150,
unchanged secondary reservations and 1 ms per 100 ms for each of
the three block services. The guest and monitor together still have
half a core. Reducing the monitor budget may delay I/O and fault
handling. The [shared contract](../../../../kernel/agentos-root-task/include/contracts/guest_scheduling_caps.h)
does not grant new capabilities.

The host checks the root and VM manager guest schedule records in
both objects and both linked executables. It checks the root's serial
record following successful monitor configuration and the guest
marker. This evidence relies on the build, host and logs. It cannot
measure actual CPU service or attest to a hostile image.

One i9-14900KF host ran seven KVM management VMs and two emulated
Cortex-A57 boards. Both series used the same runner, 512 MiB Buildroot
workload, held write, block protocol, guest36 receiver, pins 8 and 10,
serial resume logging and 50/500 ms outer voter settings. The split
ran first. The table follows acquisition order.

## Measurements

[Candidate](candidate/series.json) · [Control](control/series.json).
All intervals are µs. Hold is the guest event interval from
context-backoff to source-write-held. Drain is the recorded polling
interval. Both occur inside cut to submit. Stop is the upper bound
through dispatch. Receipt starts at cut-loop entry. Transfer excludes
setup. These intervals overlap and must not be summed.

| Source and first withdrawal | Attempts | Hold | Drain | Stop | Cut to submit | Receipt | Transfer |
|---|---:|---:|---:|---:|---:|---:|---:|
| 35 storage 1 | 3 | 1297471 | 370647 | 2945108 | 4797027 | 5988479 | 24472734 |
| 35 network | 5 | 813560 | 452239 | 3275103 | 4861607 | 6210454 | 26588909 |
| 35 storage 2 | 3 | 973826 | 359775 | 2787586 | 4215682 | 5493374 | 25997954 |
| 25 storage 1 | 4 | 963807 | 452236 | 2998224 | 4574480 | 6263573 | 28350704 |
| 25 network | 7 | 1004808 | 364208 | 3190399 | 5341197 | 6893820 | 28024161 |
| 25 storage 2 | 2 | 802413 | 455587 | 3044523 | 4339442 | 5414895 | 29143975 |

All six observed atomic readback, source and destination revocation,
duplicate denial, timer progress and TCP continuity. No sampled
guest clock moved backwards. The largest recorded guest clock
gap was 2.426 s and the largest disk visibility gap was 6.416 s.
Both overall Make commands exited 2 on application timing. All
fourteen guardians removed scratch and reported zero children.
These are single-host QEMU results only.

## Replay integrity

A private copy of candidate trial 2 with all three voter settings
changed to 100/1000 ms produced a [byte-identical report](accepted-mix.log.gz)
before the [series check](../../../../xtask/src/qualification/receiver_series/fence.rs)
was extended. That altered fixture still missed its deadline.
The checker now compares the voter timing across every pair and
rejects mixed generations. The acquisition runner hash precedes this
replay-only update. The final hash in versions.txt records the reader
change. The two unchanged series reproduce byte for byte.

Each negative trial starts with a separate extracted candidate. Repeat
the offline command after one change. Each now fails before a report.

* [Voter mix](voter-mix.log.gz) changes the three live-voter-timing
  events in t2/events.jsonl to heartbeat_ms 100 and election_ms 1000.
* [Stale manager](stale.log.gz) replaces t1/guest/source-vm_manager.elf.schedule
  with its control equivalent.
* [Changed monitor](monitor.log.gz) changes export monitor 15000 to
  export monitor 25000 in t1/guest/source.serial.
* [Duplicate](duplicate.log.gz) appends a second monitor line.
* [Mixed source](mixed.log.gz) uses the control t2 pair.
* [Compiler checks](guards.log) reject missing refills and conflicts
  with the CM5 worker and receiver profiles.

## Reproduction

Use [the storage dependencies](../../dec26/replica-stall/) and
[management prerequisites](../../dec26/live-budget/#reproduce) with
matching CPU topology, the four-board SDK and no other AOS overrides.
Acquire each series separately and inspect the failure before continuing.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
export AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
cargo xtask fetch-guest --profile buildroot.toml
AOS_FP_SOURCE_PERIOD=live-100-split35 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
AOS_FP_SOURCE_PERIOD=live-100-refill timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

The archives omit outer command records. The [candidate](candidate/offline.log.gz)
and [control](control/offline.log.gz) offline commands each exited 2.

```sh
for mode in candidate control
do
  d=$(mktemp -d)
  tar -xzf "docs/qualification/dec27/live-source35/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
done
```

## Regression gates

[Offline xtask tests](all.log.gz) passed 662 with 59 ignored using
`cargo test --locked --offline -p xtask`. Formatting, [policy](policy.log.gz)
and [make test-host](host.log.gz) passed. With the four-board SDK and
[SDL client](../../dec26/cm5-join/remoteos-sdl.digest), run the following
from a clean environment without the live overrides.

```sh
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 16-27 make test-host
timeout -k 30 2000 taskset -c 16-27 make gate
timeout -k 20 360 taskset -c 16-27 make test-serial-rx
timeout -k 30 2000 taskset -c 0-15 make gate
```

The [first gate](gate-first.log.gz) failed the paired trace drain
at generation 56 (65373713 ticks, 1.046 s). The [isolated repeat](serial-repeat.log.gz)
failed at generation 96 (62729456 ticks, 1.004 s). Both exceeded the
original 62500000 tick limit. The [gate on CPUs 0–15](gate.log.gz)
passed 27 Arm, 10 RISC-V and 10 x86-64 QEMU checks. The bounded PL011
image hashes were identical on all three runs. The serial test does
not use the source split. [Host topology](cpus.txt) differs across
these CPU sets. The rerun cannot establish why the first two missed.
Track the timing limitation under [issue 492](https://github.com/jordanhubbard/agentos/issues/492).

The parent [hosted block job](https://github.com/jordanhubbard/agentos/actions/runs/52140517213/job/161229175884)
failed to download the pinned FreeBSD DVD. A local HEAD request also
timed out after eight seconds. With the local cache, the [ISO digest](fetch-guest.log.gz)
passed. All eight [block](test-block-isolation.log.gz), eight
[network](test-network-isolation.log.gz) and two [virtualizer authority](test-virtualizer-authority.log.gz)
checks passed locally. Hosted acquisition remains open under
[issue 528](https://github.com/jordanhubbard/agentos/issues/528).

```sh
taskset -c 0-15 make fetch-guest GUEST_OS=freebsd QEMU_TEST_TIMEOUT=120
taskset -c 0-15 make test-block-isolation QEMU_TEST_TIMEOUT=120
taskset -c 0-15 make test-network-isolation QEMU_TEST_TIMEOUT=120
taskset -c 0-15 make test-virtualizer-authority QEMU_TEST_TIMEOUT=120
```
