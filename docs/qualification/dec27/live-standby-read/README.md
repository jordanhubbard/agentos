# Standby block read before live migration

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Inputs](versions.txt)

**Both series failed the application deadline.** Each passed all
functional checks and delivered one of three application receipts
in under five seconds. Keep the read disabled by default.

## What changed

In the [earlier ordinary repeat](../live-reboot/ordinary/) the interval
from import buffer verification to wrong-volume refusal was 814813 µs.
It includes controller and scheduling time. The [candidate VMM](../../../../platform/guest-vmm/guest_vmm.c)
reads one block through the existing block queues before IMPORT_READY
and checks every byte for zero. This uses block zero on the private
blank standby. Both subsequent instance checks still fetch the staged
block at 1 MiB. Neither uses the earlier read. The controller verifies
the blank volume digest and disconnected switch before staging.
There is no new grant, writable client or guest modification.

The [build and serial checks](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
restrict the opt-in to fenced live guest36 with explicit resume
logging. The marker must occur once before ring readiness. The
[series reader](../../../../xtask/src/qualification/receiver_series.rs)
compares the marker with the schedule event and receiver build, and
rejects mixed modes. This trusts the test controller and instrumented
image. A serial record cannot attest to a malicious VMM.

## Observations

Seven management VMs and two QEMU Arm boards shared one Linux host.
The same runner, 512 MiB Buildroot workload, held write, storage
protocol, guest36 schedule, serial resume logging and vCPU pins 8,10
were used throughout. The candidate series ran first. These are
order-matched trials with different workload IDs and retry counts.

Standby is preparation through pause in ms. Other times are µs.
Refusal runs from import-buffers-verified to wrong_volume_rejected.
Stop is the upper bound through dispatch. Application starts at cut
loop entry and includes retries. See the [clock definitions](../../dec26/live-budget/).

| Series and first withdrawal | Standby ms | Refusal | Attempts | Stop | Cut to submit | FIN to SYN | Application |
|---|---:|---:|---:|---:|---:|---:|---:|
| Candidate storage | 8788 | 34798 | 3 | 2524656 | 3803911 | 557792 | 4932151 |
| Candidate network | 9339 | 21868 | 7 | 2937280 | 4613146 | 1105187 | 6401661 |
| Candidate storage | 8802 | 21678 | 2 | 2812156 | 4095590 | 889435 | 5560229 |
| Control storage | 9381 | 24917 | 2 | 2460450 | 3657319 | 573129 | 4736676 |
| Control network | 8974 | 32316 | 6 | 2681638 | 4780468 | 1199070 | 6756903 |
| Control storage | 9118 | 226012 | 3 | 3145667 | 4477636 | 646714 | 5946515 |

Neither series reproduced the earlier 815 ms interval. Even removing
the entire refusal interval would leave all four misses late. In both
network-first trials the interval between download FIN and callback
SYN alone exceeded the remaining budget at submission. These samples
do not establish a causal effect or a physical timing guarantee.

[Candidate](candidate/series.json) and [control](control/series.json)
passed ownership, duplicate denial, revocation, disk, retained TCP,
clock and retry coverage checks. All six transfers recorded atomic
readback. The longest observed disk gap was 6.106167917 s. Both
series guardians and all twelve transfer guardians recorded scratch
removal and zero remaining children.

## Reproduction

Use the [lab setup](../../dec24/live-fence/#reproduce) and
[storage dependencies](../../dec26/replica-stall/) on matching
hardware. Start with unrelated AOS overrides unset. Prepopulate
the guest cache with `cargo xtask fetch-guest --profile buildroot.toml`
if needed. Each Make invocation returned 2 on the deadline. Run both.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_LIVE_RESUME_LOG=serial
export AOS_LIVE_VCPU_PAIR=8,10
AOS_LIVE_STANDBY_READ=1 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

The archives omit outer commands and include the VMM and root compile
lines. Guest event files retain their 262144-byte reservation.
[Candidate](candidate/offline.log.gz) and [control](control/offline.log.gz)
offline checks returned 1 on the deadline and reproduced their live
JSON byte for byte.

```sh
cargo build --locked --offline -p xtask
for mode in candidate control
do
  d=$(mktemp -d)
  tar -C "$d" -xzf "docs/qualification/dec27/live-standby-read/$mode/receipts.tar.gz"
  _build/cargo/debug/xtask check-live-fence -- "$d"/proof/t{1,2,3}{,/guest}
done
```

Replay rejected [missing](missing.log.gz), [late](late.log.gz),
[duplicated](duplicate.log.gz) and [altered](altered.log.gz)
standby markers in separate copies of the first candidate serial
log. Setting the build flag to [null](build.log.gz) also failed.
Replacing the second candidate with its control failed on
[mixed execution images](mixed.log.gz).

## Regressions

The [focused test](unit.log.gz) passed using
`cargo test --locked --offline -p xtask --lib receiver_requires_exact_service_set`.
[xtask](all.log.gz) passed 652 tests with 59 ignored using
`cargo test --locked --offline -p xtask`. Formatting passed via
`cargo fmt -p xtask -- --check`. [Policy](policy.log.gz) and
[host tests](host.log.gz) passed using `make GUEST_OS=none policy-check`
and `make test-host` with the [pinned client](../../dec26/cm5-join/remoteos-sdl.digest).

With the four-board SDK, run
`timeout -k 30 2000 taskset -c 16-27 make gate`.
The [first gate](gate-first.log.gz) stopped at test-serial-rx on
generation 40 with 65946953 ticks against 62500000. The direct,
control and batch segments were 19096, 18784567 and 47141957 ticks.
The batch used 46847667 ticks before Signal, 293807 in Signal and
zero drain yields. The [standalone retry](serial-retry.log.gz)
passed all 100 samples via
`timeout -k 10 240 taskset -c 16-27 make test-serial-rx`.
Keep [issue 492](https://github.com/jordanhubbard/agentos/issues/492)
open. The deadline is unchanged and a passing retry does not
establish repeatable timing.

The [full gate rerun](gate.log.gz) exited zero with 27 Arm, 10 RISC-V
and 10 x86-64 QEMU passes, including two-guest VNET routing and durable
reconciliation. All three serial runs shared the same bounded-pl011
image identifiers. The gate exercises the default build. Only the
candidate migration campaign exercises the new standby read.
