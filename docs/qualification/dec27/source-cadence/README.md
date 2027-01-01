# Source guest replenishment period and replica setup

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Trust boundary](../../../TCB.md) ·
[Toolchain, parent and source hashes](versions.txt)

**Keep the default.** All six final QEMU transfers passed functional
replay and all six missed the application deadline. The 50 ms period
had a median receipt time of 6.455 s versus 6.206 s at 100 ms.
The runs were sequential on a shared host. Retry counts and host load
varied. This comparison gives no reliable speedup or physical bound.

## Configuration and changes

One i9-14900KF ran seven KVM management VMs and two QEMU Cortex-A57
boards under TCG. Both series used the same runner, pins 8 and 10,
512 MiB Buildroot guest, guest36 receiver, serial resume log and
real held journal write. Both retained v7 export, guest priority 150,
56 extra refills, the monitor and secondary guest at 25 ms per 100 ms
each, and three block services at 1 ms per 100 ms each.
The [optional profile](../../../../kernel/agentos-root-task/Makefile)
gives the primary guest 12.5 ms every 50 ms instead of 25 ms every
100 ms. The host checks the [reservation](../../../../kernel/agentos-root-task/include/contracts/guest_scheduling_caps.h)
in the root and manager object files and linked images plus root serial.
These are configuration checks. They do not measure CPU delivery.

The first two [10 ms](timeout1/receipts.tar.gz) [attempts](timeout2/receipts.tar.gz)
at 9ddf91c1 and the initial [50 ms attempt](timeout50/receipts.tar.gz)
at 6b42c665 aborted on the first storage-first trial.
The [replica](../../../../xtask/src/qualification/replica.rs) reported
incomplete binding and EAGAIN. The guest worker got a broken pipe
during the final copy. The coordinator recorded quarantine in each case.
The outer missing RAM digest error is secondary. These runs have no
valid receipt or three-pair replay. The corresponding earlier
[100 ms control](control10/series.json) missed two deadlines and
[the next control](control50/series.json) missed three.

The [harness](../../../../xtask/src/qualification/handoff/checkpoint.rs)
now splits setup for live-100-refill and live-100-vcpu50 across the
existing replica idle windows. Pass one still precedes writer startup.
Pass two now follows [FP process identity validation](../../../../xtask/src/qualification/handoff/checkpoint/fp.rs)
and precedes timer launch. It still requires three changed sectors
and subsequent write progress. The protocol, 20 s socket timeout,
revocation, final seal, cut-loop start and application test are unchanged.
The largest interval between replica-update events in the final six
was 15.703 s. Slower hosts can still time out. The 10 ms profile was
retired before this change and has no result with the new ordering.

## Final measurements

[Candidate](candidate/series.json) · [Control](control/series.json).
All times in µs. Hold spans context-backoff to source-write-held.
Drain measures polling. Stop is the upper bound through dispatch.
Submit and receipt start at cut-loop entry. Transfer excludes setup.
The intervals overlap. Each series withdrew storage, network, then
storage first in three independent runs.

| Period and order | Attempts | Hold | Drain | Stop | Submit | Receipt | Transfer |
|---|---:|---:|---:|---:|---:|---:|---:|
| 50 storage 1 | 2 | 1436385 | 449853 | 3404265 | 5331573 | 6454547 | 32699740 |
| 50 network | 7 | 813534 | 403225 | 2961644 | 6077621 | 7718683 | 35018897 |
| 50 storage 2 | 2 | 923687 | 445397 | 2679145 | 4096294 | 5187995 | 31840853 |
| 100 storage 1 | 6 | 1037239 | 462472 | 2564057 | 4561101 | 6205853 | 25641119 |
| 100 network | 2 | 710411 | 453212 | 3011711 | 4217810 | 5722704 | 26763968 |
| 100 storage 2 | 3 | 1133609 | 452570 | 3631729 | 5314213 | 6240539 | 27897791 |

Replay checked source withdrawal, destination grant and revocation,
duplicate denial, atomic disk readback, timer progress and TCP evidence.
There were no sampled backward clock steps. The largest recorded guest
clock sample gap was 2.397 s. These measurements cannot establish
uninterrupted execution, physical fencing or cross-ISA migration.

## Reproduce

Use the [management prerequisites](../../dec26/live-budget/#reproduce),
[storage libraries](../../dec26/replica-stall/), four-board SDK and
[SDL client](../../dec26/cm5-join/remoteos-sdl.digest). Use the recorded
CPU topology with no additional AOS settings. Run each acquisition
separately. Both returned make status 2 on the application deadline.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
export AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
cargo xtask fetch-guest --profile buildroot.toml
AOS_FP_SOURCE_PERIOD=live-100-vcpu50 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
AOS_FP_SOURCE_PERIOD=live-100-refill timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

Replay in a fresh shell. The archives omit outer command records.
The checker exited 1 after emitting byte-identical results for each
series. The Make wrapper returns 2.

```sh
for mode in candidate control
do
  d=$(mktemp -d)
  tar -xzf "docs/qualification/dec27/source-cadence/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
done
```

For each negative test start with a fresh candidate. Replay rejected
the [control manager schedule](manager.log.gz) substituted for
t1/guest/source-vm_manager.elf.schedule, a [serial marker](serial.log.gz)
changed to 25000/100000 in t1/guest/source.serial, and a
[mixed series](mixed.log.gz) with control t2. None produced a report.

## Regression evidence

[xtask](xtask.log.gz) passed 665 tests with 61 ignored. Formatting,
[policy](policy-check.log.gz), [host tests](test-host.log.gz) and
[gate](gate.log.gz) passed. The gate emitted 27 AArch64, 10 x86-64
and 10 RISC-V board passes in QEMU. It used development keys.
These results carry no physical, production or formal assurance.
All four archived three-pair reports reproduced byte for byte with
the final Make wrapper, including the deadline failures.

The initial 10 ms [period assertion](sched.log.gz) caught an unchanged
period. The initial 50 ms [test](sched50.gz) incorrectly changed the
receiver expectation. Both [10 ms](sched2.log.gz) and [50 ms](sched50b.gz)
reruns passed after correction. [Compiler guards](guards.log) rejected
missing refills and conflicting settings. Parent PR 609's hosted
[block check](https://github.com/jordanhubbard/agentos/actions/runs/52153946520/job/161272136114)
timed out three times fetching the FreeBSD 15.0 DVD from archive.freebsd.org.
[Issue 528](https://github.com/jordanhubbard/agentos/issues/528) remains open.

```sh
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask
make GUEST_OS=none test-guest-scheduling-host
taskset -c 0-15 make GUEST_OS=none policy-check
taskset -c 0-15 make test-host
timeout -k 30 2000 taskset -c 0-15 make gate
```
