# Ordered QMP readback during fenced live migration

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Parent and toolchain](versions.txt) · [CPU topology](cpus.txt)

Keep the pipelined receiver scan. It finished 81.264, 59.340 and
61.928 ms earlier in the three order-matched comparisons. **All six
transfers missed the five-second application deadline.** Even the stop
upper bound through dispatch was longer in each candidate trial.
Median cut-to-application time was 5.407 s with the control and 5.571 s
with the candidate. Retry counts, TCP timing and shared host load varied.
These samples show a local improvement and cannot establish a reduction
in guest downtime.

## What changed

The [controller](../../../../xtask/src/qualification/handoff/checkpoint.rs)
already dumped one span over QMP while reading and hashing the preceding
span. The receiver reference now overlaps file reads with hashing too.
Two reusable 2 MiB frames feed a single ordered SHA-256 worker. The reader
checks span offset, size, actual file length and complete reads. It rejects
missing or extra frames. Both workers join on error. The source still uses
the original sequential consumer with the shared QMP span producer.

The paused receiver's backing-file scan runs independently in parallel.
Both reads cover all 256 frames and must find the instance and match
each other and the source digest. QMP and backing files share a trusted
lab host. A compromised controller could falsify both. There is no new
guest code, device assignment or kernel assurance claim.

## Results

[Control](control/series.json) ran first, then [candidate](candidate/series.json).
Each trial ran seven KVM management VMs and two single-vCPU QEMU Arm
virt-10.2 Cortex-A57 TCG boards on one Linux host. The 512 MiB Buildroot
workload used a held write, serial resume logging, source live-100,
receiver seven-net20-guest36 and host CPUs 8 and 10. Initial setup
overlapped host builds. Resource input hashes matched across all six
trials. Each series used one runner digest across resource and guest
controllers ([control](control/runners.txt), [candidate](candidate/runners.txt)).

Times are microseconds. Joined includes both reads. Stop is an upper
bound through dispatch. Submit and application start at cut-loop entry.
The intervals overlap.

| Series and first withdrawal | QMP | Backing | Joined | Stop | Submit | Application |
|---|---:|---:|---:|---:|---:|---:|
| Control storage 1 | 390507 | 270632 | 390878 | 2818685 | 4619195 | 5847312 |
| Control network | 380671 | 258979 | 380869 | 2593141 | 3853146 | 5328029 |
| Control storage 3 | 375797 | 253332 | 375920 | 2754020 | 4289617 | 5406919 |
| Candidate storage 1 | 309458 | 257627 | 309614 | 2868820 | 4395441 | 5571444 |
| Candidate network | 321124 | 258939 | 321529 | 2681602 | 4391131 | 6174511 |
| Candidate storage 3 | 313873 | 249988 | 313992 | 2799880 | 4023182 | 5117367 |

Both series passed functional replay and retry coverage including
ownership withdrawal, grant, duplicate denial, revocation, disk and TCP
checks. All retained atomic readback. Both clock sample sets per trial
recorded zero backward steps. The longest disk gap was 6.107535072 s.
The [control](control/result.json) and [candidate](candidate/result.json)
guardians removed scratch with zero children remaining.

## Reproduce

Use the [live lab setup and commands](../live-release/#reproduction)
with the dev runner only, first on the parent and then on this branch.
The [control](control/log.gz) and [candidate](candidate/log.gz) Make
commands both returned 2. In a fresh shell run the following from this
branch. The archives omit resource command and step status rows.
Both [control](control/offline.gz) and [candidate](candidate/offline.gz)
offline reports reproduced series.json after jq formatting, including
the deadline failures.

    for arm in control candidate; do
      d=$(mktemp -d)
      tar xzf "docs/qualification/dec27/live-qmp/$arm/receipts.tar.gz" -C "$d"
      p="$d/proof"
      FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
    done

* [Rust](rust.gz) via cargo test --locked --offline -p xtask includes
  receiver_reference_joins_failed_reads_and_checks_boundaries for split
  tokens, missing and extra bytes, aborted dumps and short reads.
* [Host](host.gz) via make test-host with a fresh BUILD_TMP_DIR.
* [Policy](policy.gz) via make GUEST_OS=none policy-check.

## Corrupt final receiver frame

Run the separate local quorum test from a shell with lab dependencies
and no AOS overrides.

    AOS_FP_TARGET_SCAN=planned-parallel-damage timeout -k 15 530 taskset -c 0-15 make qualification-live-migration BUILD_TMP_DIR="$(mktemp -d)"

[Make exited 2](damage/log.gz) as expected. The controller flipped the
last byte after staging on a paused receiver. Both readers obtained
c481b2e4… instead of the source pin ade41a1c…. The [events](damage/events.jsonl.gz)
show receiver-scan-rejected with staged-1 ownership and a reaped
receiver. The [guardian](damage/result.json) reported the specific RAM
mismatch and zero children. This is precommit refusal. It does not
restore the retired source.
