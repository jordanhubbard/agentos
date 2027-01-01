# Receiver network service timing

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Toolchain, base and source hashes](versions.txt) ·
[Trust boundary](../../../TCB.md)

**Keep the existing network reservations.** All six transfers passed
functional replay. All three 10 ms trials and two of the 20 ms controls
missed the application deadline. The median interval from dispatch
submission to application receipt rose from 1.279 s to 1.600 s.
The 10 ms interval was longer in every matched pair. Host load and
retry counts varied and the two series ran sequentially. This does
not establish the cause of the difference.

## What changed

The [optional receiver](../../../../kernel/agentos-root-task/Makefile)
uses 300 µs every 10 ms for net_pd and net_virt. The control uses
600 µs every 20 ms for each. The [root task](../../../../kernel/agentos-root-task/src/main.c)
checks the 3% share per service and the aggregate guest and network
budget over 20 ms. The 36% primary guest, 10% monitor, secondary guest,
refills, serial and block schedules are unchanged. No new capabilities
are granted. The [importer](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
checks root serial records for each service and the four compiled
guest schedule records. The rootN logs in each directory retain
the compiler invocation from each receiver build.

One i9-14900KF ran seven management VMs under KVM and two Arm
virt-10.2 boards under QEMU 10.2.1 TCG. Both used one Cortex-A57
vCPU with source and receiver pinned to [CPUs 8 and 10](cpus.txt).
Both campaigns used the same runner, live-100 source, 512 MiB
Buildroot guest, held journal write, serial resume logging and
the same independent storage and network fencing protocol.
CM5 test diagnostics also ran on CPUs 20–27 during part of the
first setup. The CM5 harness change in the parent commit was applied
after the transfers. No physical performance claim follows.

## Measurements

[Candidate data](candidate/series.json) · [Control data](control/series.json).
Each row is a fresh transfer in acquisition order. All times are µs.
RX and TX are the first receiver VMM queue observations. Submit
and receipt start at cut-loop entry. Response is the interval from
submit to receipt. Stop is the upper bound through dispatch and
transfer excludes setup. These intervals overlap.

| Period and first withdrawal | Attempts | RX | TX | Submit | Response | Receipt | Stop | Transfer |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 storage 1 | 3 | 246947 | 327585 | 4697764 | 1596982 | 6294746 | 3061395 | 29039900 |
| 10 network | 6 | 163257 | 260047 | 4643895 | 1744070 | 6387965 | 2870827 | 27111584 |
| 10 storage 2 | 7 | 155206 | 251439 | 6254978 | 1600408 | 7855386 | 3193568 | 27869705 |
| 20 storage 1 | 3 | 81282 | 126369 | 4614765 | 1278916 | 5893681 | 3101674 | 26741726 |
| 20 network | 3 | 190624 | 231515 | 4195624 | 1286065 | 5481689 | 2691433 | 28976805 |
| 20 storage 2 | 2 | 100977 | 134403 | 3758467 | 1049516 | 4807983 | 2808751 | 26053420 |

The last candidate missed five seconds before submit. Earlier first
RX in the network-first candidate did not yield an earlier reply.
All six retained atomic readback, revocation, grant, duplicate denial,
TCP continuity and timer progress. The largest clock sample gap
was 1.712 s. No sampled guest clock moved backwards.

## Reproduction

Use the [management prerequisites](../../dec26/live-budget/#reproduce),
[storage dependencies](../../dec26/replica-stall/), four-board SDK and
the recorded topology. Start with no extra AOS options. Run separately.
Both Make invocations returned 2 on the application limit.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_RECEIVER_CPU=1
export AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
cargo xtask fetch-guest --profile buildroot.toml
AOS_LIVE_PERIOD=seven-net10-guest36 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
AOS_LIVE_PERIOD=seven-net20-guest36 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

In a fresh shell extract the filtered resource and original guest
records. [Candidate](candidate/offline.log.gz) and [control](control/offline.log.gz)
offline replay returned checker status 1 after reproducing the two
original reports byte for byte. The Make wrapper returns 2.

```sh
for mode in candidate control
do
  d=$(mktemp -d)
  tar -xzf "docs/qualification/dec27/receiver-net10/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
done
```

Each negative case starts with a separate candidate extraction.
Change just one t1/guest/target.serial line from 300/10000 to
600/20000 for [net_pd](net_pd.log.gz) or [net_virt](net_virt.log.gz).
Alternatively move [t1/guest/vm_manager.elf.schedule](missing.log.gz)
aside or substitute the [entire control t2](mixed.log.gz).
All four failed before producing a report.

## Local regressions

- `cargo fmt -p xtask -- --check` passed. [xtask tests](tests.log.gz)
  with `cargo test --locked --offline -p xtask` passed 665 and ignored 61.
- [Policy](policy-check.log.gz) and [host tests](test-host.log.gz) passed
  with `taskset -c 0-15 make GUEST_OS=none policy-check` and `make test-host`.
- [QEMU gate](gate.log.gz) passed 47 board checks with
  `timeout -k 30 2000 taskset -c 0-15 make gate` outside the live
  trial environment. AArch64 accounted for 27, x86 for 10 and RISC-V
  for 10. The separate live deadline remains open.
