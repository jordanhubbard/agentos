# Did the receiver read the staged volume?

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Build inputs](versions.txt) ·
[Trust assumptions](../../../TCB.md)

**All three new live transfers passed functional replay. All three missed
the five-second application deadline.** The staged volume read is only
one part of the delay. In the first trial the entire interval from import
buffer verification to wrong-volume rejection took 36.471 ms on the host.
The application missed its deadline by 454.162 ms.

## Why the rejection status was insufficient

The [VMM](../../../../platform/guest-vmm/guest_vmm.c) returns IMPORT_REJECT
for incompatible state, a failed disk read and an instance mismatch.
Previously the controller recorded a wrong-volume rejection on any of
these paths. This is a gap in the evidence. It does not show a previous
transfer used an incorrect disk.

For each submission the [controller](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
poisons 24 bytes of [private scratch](../../../../kernel/agentos-root-task/include/contracts/guest_export.h)
on the stopped board. The VMM clears that slot before structural checks.
It reports the elapsed physical counter ticks and observed ID only after
a successful block read at 1 MiB with 16 lowercase hex digits followed
by a newline. The read includes time waiting for service. These are
emulated ticks, not host timestamps or physical hardware measurements.

The first probe changes the expected ID while keeping the staged disk
intact. The controller checks the challenge still present on the page,
requires rejection and verifies the actual ID against the workload.
The deliberately incorrect frequency must yield a cleared sample.
The subsequent valid import requires another sample of the same disk
ID. No extra disk request, guest change or new capability is involved.

[Live replay](../../../../xtask/src/qualification/receiver_series/probes.rs)
reconstructs the challenge, binds both observed IDs and counter frequency
to the workload and verifies event order and agreement with the receipt.
[Fresh series](../../../../xtask/src/qualification/receiver_series/fence.rs)
require the observations. Legacy archives without any of these fields
remain readable. A trusted controller and intact local logs are required.
An actor who rewrites every record could remove all new fields to mimic
a legacy archive. The evidence cannot attest to storage authenticity.

## Live measurements

[Series](live/series.json) · [Receipts](live/receipts.tar.gz) ·
[Runner hashes](live/runners.txt) · [Guardian](live/result.json)

One Linux host ran seven x86 KVM management VMs and two Arm virt-10.2
Cortex-A57 boards under TCG with one vCPU each, pinned to CPUs 8 and 10.
The 512 MiB Buildroot guest used the live-100 source, held write, drain
retry and seven-net20-guest36 receiver. Withdrawal gives the first
resource fenced. All times below are milliseconds. Read durations use
the emulated 62.5 MHz counter. Host probe spans import-buffers-verified
to wrong_volume_rejected. Stop is the upper bound through dispatch.
Receipt starts at cut-loop entry. The intervals overlap.

| Withdrawal | Rejected read | Accepted read | Host probe | Stop | Receipt |
|---|---:|---:|---:|---:|---:|
| Storage | 20.058 | 9.447 | 36.471 | 2557.678 | 5454.162 |
| Network | 342.439 | 0.673 | 406.308 | 2896.084 | 5640.737 |
| Storage | 73.863 | 10.048 | 87.179 | 2621.423 | 5681.142 |

Each trial retained atomic readback, independent storage and network
fencing checks, disk writes, a retained HTTP transfer and a separate TCP
callback. No backward clock samples were recorded. Maximum disk gap was
5.758882106 s. Submission to application receipt took 1.292, 1.204 and
1.650 s. This series diagnoses stages. It does not compare optimizations
or qualify arbitrary workloads, physical fencing or uninterrupted service.

## Reproduction and negative controls

Follow the [previous setup](../source-block50/#reproduce) including
private storage dependencies, management tools and four-board SDK.
Run the stopped test in a fresh shell before setting live overrides.

    cargo xtask fetch-guest --profile buildroot.toml
    timeout -k 20 700 taskset -c 0-15 make qualification-checkpoint-import
    export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
    export AOS_RECEIVER_CPU=1 AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
    export AOS_LIVE_PERIOD=seven-net20-guest36
    AOS_FP_SOURCE_PERIOD=live-100 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"

The [v5 stopped import](stopped/result.json) passed with activation
disabled. [Live Make](live/log.gz) returned 2 on the deadline. Both
guardians removed scratch and reported zero remaining children.
Replay in a fresh shell. Resource command and step status rows are omitted.

    d=$(mktemp -d)
    tar xzf docs/qualification/dec27/import-volume/live/receipts.tar.gz -C "$d"
    p="$d/proof"
    FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence

[Fresh extraction](clean.gz) reproduced the report after jq formatting
and repeated the deadline failure. On separate extractions edit t1
and run the same command. Each case failed before report generation.

* Change the [observed ID](observed.gz) from 18f55709d14adcbf to
  28f55709d14adcbf or set the [challenge](challenge.gz) to the original
  ID in volume_rejection in guest/events.jsonl, guest/result.json and
  transfer.json together.
* Separately change only guest/events.jsonl. Set [accepted ticks](zero.gz)
  to zero, [volume_sample_cleared](stale.gz) to null or the
  [sample size](size.gz) to 23. Keep the journal length unchanged.

The two archived [candidate](old-candidate.gz) and [control](old-control.gz)
series from the previous experiment replayed with their original outcomes.
[Rust](rust.gz) passed with cargo test --locked --offline -p xtask,
including short, poisoned and wrong-instance samples and duplicate or
missing evidence. [Policy](policy.gz) passed with make GUEST_OS=none policy-check.

## Adjacent register state and OS regressions

The v6 FP bank ends at word 504. The [positive import](fp-guest/result.json)
activated with [matching register evidence](fp-guest/probes.jsonl).
The [damaged receiver](fp-reject/probes.jsonl) recorded a mismatched FP
bank. It [remained staged](fp-reject/result.json) with zero writers,
the switch disconnected and activation false. This is a controlled
register experiment on trusted QEMU inputs. It does not qualify migration
at arbitrary guest PCs.

    AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 timeout -k 20 760 taskset -c 0-15 make qualification-checkpoint-fp-guest
    AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 timeout -k 20 760 taskset -c 0-15 make qualification-checkpoint-fp-reject
    timeout -k 30 2000 taskset -c 0-15 make gate

[The gate](gate.log.gz) passed test-host and 47 board checks with
the live overrides unset, including 27 Arm, 10 x86 and 10 RISC-V checks.
