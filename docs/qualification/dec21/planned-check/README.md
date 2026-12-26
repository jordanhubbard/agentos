# Planned v7 migration and atomic ownership readback

[Criteria](../../acceptance.md#parallel-final-ram-verification-on-planned-migration) ·
[Launch](../../receiver.md#planned-parallel-validation) ·
[Trust boundary](../../../TCB.md#local-v7-ownership-readback)

## Experiment

One Linux host ran private AArch64 virt-10.2 Cortex-A57 QEMU boards
with 2 GiB each and the 512 MiB Buildroot diagnostic guest. The direct
v7 EL0 test moved a constrained execution context, RAM and independent
storage with a retained network peer. It exercised the clock, floating
point witness and background job. The primary had no spare on the
planned path. Each run used its own local quorum and nbdkit services.
Three trials ran concurrently in separate workspaces in each new cohort.
Host load was uncontrolled. Timing differences cannot establish causality.

The controller holds the receiver paused and overlaps a QMP dump with
a scoped read through the validated host frame map. Each digest must
match the other and the frozen source. The timing lower bound subtracts
the enclosing interval and one microsecond for rounding from the two
reader durations. It measures wall time overlap. CPU savings were not measured.
The write grant still requires the committed cut and disk checks.
The new quorum code checks all three records at one revision after a
denied reversal. An independent TTL check still follows.

## Replay results

|Cohort|Application callbacks in ms|Outcome|
|---|---|---|
|[Serial control](serial.json) from [previous runs](../provider-loss/normal)|5267.048, 4876.297, 4476.289|Deadline missed|
|[Parallel, earlier reads](planned.json)|4756.447, 5584.319, 4404.168|Deadline missed|
|[Parallel, atomic](atomic.json)|4423.276, 4371.035, 4384.494|Passed|
|[Repeat](repeat.json)|4513.472, 4495.895, 4393.066|No shortened retry exercised, standalone gate failed|
|[Combined atomic](combined.json)|All six below 5000|Passed, two trials exercised shortened retries|

These six trials had a minimum measured overlap of 299.226 ms and a
largest final stop upper bound of 3352.207 ms. The longest guest disk
progress gap was 5129.894 ms. No guest clock samples went backwards.
The largest clock sample gap was 1162.559 ms. These measures describe
different intervals. A passing callback does not imply uninterrupted
execution. No physical cluster, cross-ISA migration, general kernel
state restore or unmodified distribution compatibility follows.

The damage and spare directories preserve the two expected failures.
Each injection flipped the final byte before either reader ran. The
readers agreed on a digest different from the pinned source. The
controller recorded a denied write, retained staged-1 and reaped the
board with no commit, writer grant or dispatch. The spare case used
replace-parallel-damage with the same launch variables.

[Quorum excerpts](quorum.jsonl) cover a reservation, controller restart,
natural lease expiry and reload from a sealed copy after two refused
receivers. Reload took 14.291 s to callback. The disposable readback
test passed twice. The common revision survived an unrelated write.
A split revision, leased audit, wrong predecessor, missing cooldown
lease and foreign owner each produced the expected refusal. A rejected
read after commitment cannot undo the ownership change.

## Provenance and reproduction

The final two lines of versions.txt identify the parent revision and
the cached NVMe build checkout. tested.sha256 identifies files copied
into that checkout. Each delta lists earlier substitutions. The base
overlay omitted quorum/commit.rs and quorum/decision.rs from the copy
and retained the checkout's earlier decision implementation. It ran
the planned and damage controls and the board gate. The atomic overlay
ran the first atomic series, cluster, cooldown and controller restart.
The readback overlay added the disposable fault suite and ran reload.
The tested overlay added replay checks, ran the repeat series and
reran the fault suite. The additional Rust integration test uses
fixtures.sha256. The build reused prepared SDKs and guest images.

```sh
proof=docs/qualification/dec21/planned-check
sha256sum --strict -c "$proof/tested.sha256" "$proof/fixtures.sha256" "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
make test-host policy-check
make qualification-desktop-write
FP_RUNS="$(echo "$proof"/atomic/checkpoint-* "$proof"/repeat/checkpoint-*)" make qualification-check-fp-series
make gate
```

For individual checks substitute the atomic, repeat, planned or
../provider-loss/normal directory alone. Each report retains its own
coverage and deadline outcome. The old readback format omits both
snapshot and predecessor. It cannot be pooled with atomic receipts.
The verifier trusts local evidence. Rewriting an entire history lies
outside its threat model. See [mutation outcomes](refusals.txt) and
[host checks](checks.txt). The ignored write test ran separately on
temporary storage. Compact receipts omit relay payloads, launch paths
and unrelated events. They are sufficient for the replay CLI.

The [decision events](decisions.jsonl) preserve the two controller
fault sequences. In both, workers died before and after commit and
the supervisor read back revision 7. Two replacement workers raced
in the restart case. Exactly one obtained the permit. The separate
controller-loss test on the tested overlay received no reply from
a minority and killed the claimant after the durable claim. The
duplicate was refused and the receiver stayed inactive. This preserves
exclusivity at the cost of availability. The supervisor stayed alive.

The [base board gate](gate.txt) passed 25 AArch64, ten RISC-V and
ten x86-64 checks including the two-guest VNET scenario. It predates
the quorum changes and does not test the migration deadline.
Private command logs and intermediate manifests are retained locally
under _build/evidence/planned-check-Ui8xyJ.
