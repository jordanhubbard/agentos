# Installed PC99 and Arm virt under two QEMU TCG settings

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Parent](base) · [Versions and CPUs](versions) ·
[Order](order)

The prior [installed trials](../arm-interval/) missed the PC submit
deadline and the Arm event minimum on some runs. Both installed targets
have one vCPU. Here the default uses QEMU's tcg accelerator. The opt-in
test sets tcg,thread=single on both installed targets, including the Arm
restart. It leaves the installation path, manager VMs, target binaries,
CPU models and admission checks unchanged. The controls use the same
explicit -accel option without the thread override. PC has the q35
default of one vCPU. Arm specifies -smp 1. Every trial rebuilds the
management images with fresh keys and installs to private regular files.

## Reproduction

Use the [installed-pair prerequisites](../arm-interval/#reproduction).
This lab has four groups of four efficiency cores with a shared L2 per
group. Each round ran all four groups concurrently on one Linux host.
Affinity does not reserve CPU, storage, power or memory bandwidth.
Run in Bash on an equivalent lab with sufficient temporary disk space.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
d=$(mktemp -d)
for round in 1 2;do
for start in 16 20 24 28;do
if test $(( (start/4+round)%2 )) = 1;then mode=single;else mode=reconcile;fi
name=$mode$start
echo "$round $start $name $(date -u +%FT%T)" >>"$d/order"
( MGMT_RESULT="$d/$name" taskset -c "$start-$((start+3))" make GUEST_OS=none "qualification-management-pc-$mode" >"$d/$name.log" 2>&1&&rc=0||rc=$?;echo $rc >"$d/$name.rc";echo "$name $rc $(date -u +%FT%T)" ) &
done;wait
done
cat "$d"/*.rc
```

Each .rc holds the corresponding Make exit code. The loop collects
all results and does not aggregate verdicts. Review failures even if
other trials succeeded. The results here omit interactive identity
strings, SSH ports and private credentials. Recheck the committed
captures with the following commands.

```sh
make GUEST_OS=none qualification-management-pc-replay
make GUEST_OS=none qualification-management-pc-single-screen
cargo test --locked --offline -p xtask --test management
make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The first target verifies the archive. A separate screen requires
all four single-thread runs to have passed. Successful pairs also
undergo the existing detailed launch, ordered grant, disk, SSH,
restart and retirement checks. The [comparison reader](../../../../xtask/tests/management/tcg.rs)
checks the recorded affinity, order, both process argument vectors
from procfs and the thread identity on captured Arm submissions.
This assumes trusted local logs. The launch records are sampled after
the PC submission attempt. The measured submit_us ends when the SSH
wrapper returns. The subsequent inspection and diagnostic collection
are outside its eight-second deadline. A partial archive with only
the first round was [rejected](partial.gz).

## Verdict

**Keep default TCG.** Default passed 2/4. Single-thread TCG passed
0/4. Each had two PC SSH timeouts, so changing the accelerator did
not eliminate that failure. This small crossover cannot establish
relative reliability or explain the earlier failures.

| Round | CPUs | TCG | PC submit µs | PC through inspection µs | Arm events | End-to-end verdict |
|---|---|---|---:|---:|---:|---|
| 1 | 16–19 | single | 8034469 | — | — | PC timeout |
| 1 | 20–23 | default | 7712815 | 8070288 | 4654 | pass |
| 1 | 24–27 | single | 6364127 | 6668311 | 6309 | restart failure |
| 1 | 28–31 | default | 7009369 | 7309539 | 5750 | pass |
| 2 | 16–19 | default | 8034722 | — | — | PC timeout |
| 2 | 20–23 | single | 7175230 | — | 2000 | Arm progress refused |
| 2 | 24–27 | default | 8034069 | — | — | PC timeout |
| 2 | 28–31 | single | 8048341 | — | — | PC timeout |

Missing through-inspection values mean the combined PC report was
not published. The [single20 PC receipt](single20/reconciled.json)
does show retirement before Arm failure. [Arm timing](single20/arm-interval.json)
shows 500.230 ms with 189 then 2,000 events, below 4,096. All recorded
Arm submissions measured at least 500 ms. The [raw summary](summary.jsonl)
also includes scheduler deltas across the SSH submission. They cannot
isolate guest execution from setup or other vCPU activity.

[Single24](single24/result.json) reached the [guarded retry](single24/arm-runtime-restart/control-loss.json)
during Arm restart. The test returned OS error 11 before saving a
complete late frame. The number of bytes received is unknown.
The host did not establish whether the target sent a reply.

All four timed-out PC sessions had a confirmed retired job at the
second inspection. In [reconcile24](reconcile24/timeout-0.json) the
first read refused incomplete evidence. The [second read](reconcile24/timeout-1.json)
confirmed the same request at 15,087,888 µs from launch. No new grant
was submitted. Failure remains the verdict. The other three first
inspections already had receipts, even where an earlier separately
sampled serial record was still growing.

[Archive replay](replay.gz) passed. The [screen](screen.gz) exited 2
with 0/4 as required. [Host regression](host.gz) passed 716 focused
tests with 195 ignored. The [management binary](full.gz) passed 13
tests with 13 opt-in cases ignored. No operating system code or
production launcher changed. No OS gate or physical test ran.
