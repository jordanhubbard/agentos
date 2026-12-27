# Single-thread TCG for the exporting board

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Tools, runner and sources](versions.txt) ·
[Trust boundary](../../../TCB.md)

**Keep default TCG.** All six transfers passed the functional checks.
Zero of three single-thread trials and one of three default trials
received an application response within five seconds. Both series
failed the application gate. Median receipt time was 5.328060 s with
the candidate and 5.383859 s with the control. The small difference
does not establish a speedup. The six boots ran sequentially on one
shared host with different numbers of context refusals.

## Configuration

The [launcher](../../../../xtask/src/qualification/handoff.rs) allows
AOS_LIVE_SOURCE_TCG=single for fenced, pinned live transfers with
the held write and receiver CPU sampling. The option selects
tcg,thread=single for the source. It cannot be combined with the
receiver TCG option. Both emulators still use one Cortex-A57 vCPU,
virt-10.2 and 2 GiB. QMP must report a separate live vCPU thread
and the host must confirm the requested CPU mask. The destination
uses default TCG. The [receipt](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
records the opt-in, and [replay](../../../../xtask/src/qualification/receiver_series.rs)
compares it with the unique source and receiver launches, placement,
held write and grant. The reader rejects mixed source modes.

Both series used seven KVM management VMs and two Arm boards under
QEMU 10.2.1 on the same i9-14900KF. The source used live-100, the
receiver seven-net20-guest36 and the CPU pins were 8 and 10 on the
[local topology](cpus.txt). The Buildroot workload, 512 MiB guest RAM,
storage and network authorities, probes, timer, retry policy and
deadlines stayed fixed. The logs depend on a trusted controller.
These trials cannot establish physical performance or host isolation.

## Measurements

[Candidate](candidate/series.json) · [Control](control/series.json).
Times are µs. Rows are in acquisition order. Hold spans context-backoff
to source-write-held. Drain is the polling interval. Stop is the upper
bound through dispatch. Submit and application receipt start at cut-loop
entry. Transfer excludes setup. These intervals overlap.

| TCG and first withdrawal | Attempts | Hold | Drain | Stop | Submit | Receipt | Transfer |
|---|---:|---:|---:|---:|---:|---:|---:|
| Single storage 1 | 4 | 332826 | 460207 | 2976759 | 3938783 | 5328060 | 26766471 |
| Single network | 6 | 741291 | 459320 | 2640974 | 4303591 | 5588025 | 26639818 |
| Single storage 2 | 4 | 785665 | 460714 | 2638501 | 4041511 | 5184025 | 26391456 |
| Default storage 1 | 5 | 603257 | 353423 | 2681713 | 3886953 | 5383859 | 26852214 |
| Default network | 3 | 954568 | 464003 | 2653522 | 4173136 | 5642585 | 26839420 |
| Default storage 2 | 2 | 377940 | 406963 | 2613278 | 3487913 | 4646744 | 25742785 |

Every submission occurred before five seconds. The additional
submit-to-receipt interval ranged from 1.143 to 1.497 s. The first
single-thread trial reached its held write earliest but spent 1.389 s
after submission. All six verified atomic readback, revocation, grant,
duplicate denial, timer progress and TCP continuity. No sampled guest
clock moved backwards. The largest sample gap was 1.930 s.

## Reproduction

Follow the [management setup](../../dec26/live-budget/#reproduce)
and [storage dependencies](../../dec26/replica-stall/). Use the
four-board SDK and a clean environment without other AOS options.
Acquire each series separately. Both Make invocations returned 2 on
the deadline failure.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
cargo xtask fetch-guest --profile buildroot.toml
AOS_LIVE_SOURCE_TCG=single timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

In a fresh shell replay the two archives. Each contains guest events
and filtered resource events without outer command records. The
[candidate](candidate/offline.log.gz) and [control](control/offline.log.gz)
reports matched acquisition byte for byte. The checker returned 1
on the application deadline and the Make wrapper returns 2.

```sh
for mode in candidate control
do
  d=$(mktemp -d)
  tar -xzf "docs/qualification/dec27/source-tcg/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
done
```

Each negative test used a fresh candidate copy. The reader rejected
[removing source_tcg](marker.log.gz) or [changing it to double](forged.log.gz)
in t1/guest/result.json, [changing the source command](launch.log.gz)
to default TCG with 14 padding spaces in t1/guest/events.jsonl,
and [replacing t2](mixed.log.gz) with the full control t2 pair.
None produced a report. The [integration test](../../../../xtask/tests/live_migration.rs)
also rejects unmarked, invalid and duplicate source accelerator settings.

## Regression checks

[Rust](tests.log.gz) passed 665 tests with 61 ignored. Formatting,
[policy](policy-check.log.gz), [host](test-host.log.gz) and
[gate](gate.log.gz) passed. The gate produced 27 AArch64, 10 x86-64
and 10 RISC-V board passes. The [cached DVD](iso.sha256) matched
the profile and [staging](fetch-guest.log.gz) verified the digest.
All eight [block](test-block-isolation.log.gz), eight
[network](test-network-isolation.log.gz) and two
[authority](test-virtualizer-authority.log.gz) QEMU checks passed.

Use the four-board SDK, pinned SDL client and no live overrides.

```sh
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask
taskset -c 0-15 make GUEST_OS=none policy-check
taskset -c 0-15 make test-host
timeout -k 30 2000 taskset -c 0-15 make gate
taskset -c 0-15 make fetch-guest GUEST_OS=freebsd QEMU_TEST_TIMEOUT=120
taskset -c 0-15 make test-block-isolation QEMU_TEST_TIMEOUT=120
taskset -c 0-15 make test-network-isolation QEMU_TEST_TIMEOUT=120
taskset -c 0-15 make test-virtualizer-authority QEMU_TEST_TIMEOUT=120
```

Hosted jobs for [610](https://github.com/jordanhubbard/agentos/actions/runs/52165536087/job/161309298997)
and [611](https://github.com/jordanhubbard/agentos/actions/runs/52165966342/job/161311135412)
each timed out three times connecting to archive.freebsd.org for the
FreeBSD 15.0 arm64 DVD. A [local HEAD](head.log) also timed out
with an eight-second connection limit. Cached execution cannot
establish fresh acquisition. [Issue 528](https://github.com/jordanhubbard/agentos/issues/528)
remains open.
