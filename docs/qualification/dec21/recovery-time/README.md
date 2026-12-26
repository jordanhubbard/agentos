# Controller loss to application response

[Issue 457](https://github.com/jordanhubbard/agentos/issues/457) ·
[Acceptance](../../acceptance.md#timed-recovery-readback) ·
[Setup and commands](../../volume.md#timing-recovery-from-a-storage-grant) ·
[Previous measurements](../committed-state/README.md)

## Scope

Each intact trial kills a local controller after granting storage
writes, before dispatch. Its replacement uses a sealed guest cut,
retained TCP gateway, separate prebooted board and a new provider.
The application interval ends at receipt of the guest's own digest.
The observer, local quorum and machine survive. These measurements
cannot establish guest pause, crash recovery without a seal, physical
handoff, or transparent cross-architecture execution.

The Linux x86-64 lab used three loopback etcd voters, NBD, separate
2 GiB QEMU virt-10.2 Cortex-A57 TCG boards, a 512 MiB v7 Buildroot
guest, continuous writes and native IPC pressure. The host was shared
with other qualification processes and the soak. These are individual
observations. No attribution of timing differences to one change is
justified by the sample size or host scheduling.

## Decisions

1. Retain a third slot before timing either path. Compare identical
   loss points. The original default matrix remains available.
2. Verify the original QMP RAM reader against the stopped memory
   backing. Keep the whole mapped frame list, token check, export
   digest and separate post-commit register and RAM checks.
3. Keep the guest's 25 ms budget per 100 ms. The optional
   [primary monitor schedule](../../../../kernel/agentos-root-task/src/main.c)
   changes the VMM's refill rate and list capacity. A short period
   shared by both had [previously missed the target](../../results.md#download-completion-to-callback-on-v7).
   No priority or capability changes. The kernel proof boundary is unchanged.
4. After exclusive custody, overlap private file preparation with
   retirement. The copy worker shares the host process trust boundary.
   It is passed private paths and a digest. In direct mode it retains
   the open input descriptor for later loading. No worker writes to
   guest frames during retirement. Both operations join before admission.
5. Enforce the deadline separately from functional recovery. The
   [checker](../../../../xtask/src/qualification/recovery_integrity.rs)
   recomputes phases from raw children. A partial pair of successful
   [direct](crossdirect457-parent.json) and [file](crossfile457-parent.json)
   trials was [refused](partial.txt) as intended.

## Source and tests

Source parent 7fb1618177, private Linux scratch base 286709131b.
The [overlay](documented.sha256) records the files checked for the
final pipeline runs. Each earlier delta lists substitutions relative
to the overlay. The source changes below were incremental. The final
runbook and this evidence followed the experiments. The [component
checks](checks.txt) ran `cargo test --offline -p xtask`,
`make qualification-desktop-write` and `make test-host policy-check`
on the [pipeline overlay](pipe-delta.sha256). The SATA test is run
separately. The [audit overlay](audit-delta.sha256) preceded the
optional pipeline. The checked-in extracts omit sensitive guest RAM,
the private seal, credentials and host command lines. The deadline
command requires original local parent and sibling evidence directories.

Two older scratch copies failed before starting a guest because the
first manifest omitted guest_fp.h, which still used the old two-argument
function in those trees. See [first](loss457-build.txt) and
[second](final457-build.txt) compiler errors and
[cleanup](loss457-build.json) [results](final457-build.json).
The corrected overlay includes the header. Its hash was verified
on the earlier successful trees. The two corrected trees also matched
the comparison tree for tracked kernel, platform, Make fragments,
xtask and guest test sources before the reruns.

## Independent RAM checks

| Overlay and path | Backing µs | QMP µs | Callback µs | Records |
|---|---:|---:|---:|---:|
| [Initial direct](compare457direct.json) | 300544 | 396791 | 5512038 | 22 |
| [Initial file](compare4571.json) | 301530 | 394176 | 5263545 | 23 |
| [Short VMM direct](cross-direct.json) | 434777 | 540452 | 4774010 | 22 |
| [Short VMM file](cross-file.json) | 368092 | 480269 | 5079577 | 23 |

All four comparisons agreed. [Initial](compare-delta.sha256) runs
used the seven-service schedule and granted fault directly via
`make qualification-fp-recovery` with AOS_RECOVERY_SCAN=compare-parallel.
The [later checks](strict-delta.sha256) used the single-case commands in
the runbook. Two concurrent readers can contend with each other.
QMP was slower in these observations, and remains a comparison control.

## Timing and outcomes

| Staging and schedule | Direct µs | File µs |
|---|---:|---:|
| [Baseline seven services](timed-delta.sha256) | [5822157](timed-direct.json) | [5656352](timed-file.json) |
| [Short VMM](monitor-delta.sha256) | [5002599](mon-direct.json) | [4476339](mon-file.json) |
| [File overlap only](overlap-delta.sha256) | — | [4730037](overlap.json) |
| [Both paths overlap](paired-delta.sha256) | [4175928](paired-direct.json) | [4548867](paired-file.json) |
| [Repeat with stricter receipt checks](strict-delta.sha256) | [5002077](strict-direct.json) | [4916080](strict-file.json) |

The last two pairs use the same recovery implementation. The first
pair met the deadline. The second direct transfer missed by 2077 µs.
The two direct dispatch times were nearly equal. Guest response after
dispatch accounted for 1262882 and 2089522 µs respectively. All times
use the original five-second exclusive upper bound.

### Regression gates

The [baseline matrix](timed457-parent.json), [first matched
matrix](paired457-parent.json) and [repeat](strict457-parent.json)
all passed the five functional checks. In each, the timer mutation
was rejected at word 320, a byte change at the end of RAM failed
the digest, and swapping frames failed map validation. These faults
occur after ownership commit. The outer logs for the recovered board
show a paused receiver, idle NIC and denied provider write. No recovered
writer or dispatch followed. Each child cleaned up scratch and had
zero remaining children.

| Run | Timer | Last RAM byte | Frame order |
|---|---|---|---|
| Standard periods | [Rejected](timer-timed.jsonl) | [Rejected](damage-timed.jsonl) | [Rejected](map-timed.jsonl) |
| Short VMM | [Rejected](timer-paired.jsonl) | [Rejected](damage-paired.jsonl) | [Rejected](map-paired.jsonl) |
| Repeat | [Rejected](timer-strict.jsonl) | [Rejected](damage-strict.jsonl) | [Rejected](map-strict.jsonl) |

The [deadline replay](series457.json) of the two matched matrices
verified ten distinct cuts. Make returned 2 for the timing failure.
Submitting the first matrix twice was [rejected](duplicate.txt).
This check used the final checker on the same runtime path. The first
matrix preceded the stricter parent summary and the second preceded
the offline checker. The checker recomputes the time windows from
the child logs, including the exact loss instant. It does not rely
on the aggregate flag.

The [monitor overlay](monitor-delta.sha256) ran
`timeout -k 30 1800 make gate` with 45 [board pass markers](gate.txt)
on AArch64, x86-64 and RISC-V. The selected root task and Makefile
are unchanged since that gate. The later host-side changes ran
separately through the dedicated suites. The opt-in schedule is
exercised by the recovery runs. No physical device was used.

### Two-buffer trials

The final copy profile uses at most two circulating 2 MiB buffers per
RAM copy. One thread writes frames and the other hashes the exact
buffers in order. The worker has no QMP or NBD role. The test includes
short input, excess data, failed writes, an incorrect pin and a
noncontiguous output map. No asynchronous consumer survives the join.

| Concurrent series | Direct µs | File µs |
|---|---:|---:|
| A | [5184790](lossfix457-direct.json) | [6603466](lossfix457-file.json) |
| B | [4991439](finalfix457-direct.json) | [6615542](finalfix457-file.json) |

[Direct A](lossfix457-direct.jsonl) and [direct B](finalfix457-direct.jsonl)
reported 284233 and 287285 µs respectively for sealed frame loading.
In [file A](lossfix457-file.jsonl), disk preparation took 276677 µs
alongside 255700 µs of RAM loading. The negative submissions alone
took 953565 µs. [File B](finalfix457-file.jsonl) also missed the
target. Keep the pipeline opt-in. Faster staging in an individual
run does not establish bounded callback latency.

For an additional workload sensitivity check, use the pipeline settings
in the runbook with `AOS_INTEGRITY_CASE=direct AOS_FP_JOB=background-plain`.
The first run [cancelled](cancelled.json) before an eligible cut after
[12 refusals](cancelled.jsonl). It checked the resumed source, revoked
the provider and released the slot. A [fresh run](bg.json) logged a
[matching FP witness](bg.jsonl) at nice +10, preserved TCP and 20
journal records, and took 5918599 µs. Neither attempt enters the
two-matrix timing series. Workload priority stays unchanged by default.

### Matrix admission

[Series A](lossfix457-parent.json) completed the
[timer](timer-lossfix457.jsonl), [RAM](damage-lossfix457.jsonl) and
[map](map-lossfix457.jsonl) fault cases. Combining it with a different
profile produced the expected [rejection](mixed.txt).

[Series B](finalfix457-parent.json) completed the
[timer case](timer-finalfix457.jsonl). The next child
[failed](missed-damage.json) before injecting RAM corruption.
[All 12 attempts](missed-damage.jsonl) showed one or two occupied
interrupt list registers. Ten sampled the expected EL0 loop.
The loop check alone cannot authorize a cut. The source resumed,
the FP witness matched and storage was revoked. The parent rejected
the missing supervised precopy and never started the map case.
Exclude B from deadline replay and retain its individual observations.
[Issue 458](https://github.com/jordanhubbard/agentos/issues/458)
tracks capture exhaustion separately.

[Fresh series C](repeat457-parent.json) completed all five cases.
[Direct](repeat457-direct.jsonl) took 5732339 µs and
[file](repeat457-file.jsonl) took 4453839 µs. The receiver rejected
the altered [timer](timer-repeat457.jsonl), [RAM](damage-repeat457.jsonl)
and [map](map-repeat457.jsonl). [Deadline replay](pipe-gate457.json)
of A and C verified ten distinct cuts and the four application intervals.
Three of four missed five seconds. Make exited 2 as required.
Both functional matrices passed. Issue 457 remains open.
