# Arm admission with per-process utilization hints

Keep the launch defaults. Both groups failed every admission. Raising
the target's requested minimum utilization also missed both secondary
[criteria](criteria.txt). The [eight observations](live/screen.json)
do not establish a frequency change or a cause for the slow progress.

| Target minimum | Jobs passed | Lowest fourth counter | Longest submission (ms) |
| --- | ---: | ---: | ---: |
| 0 | 0/4 | 3150 | 1200.543 |
| 1024 | 0/4 | 2756 | 1327.267 |

Follow the [thread comparison](../arm-tcg-threads/) prerequisites and
image preparation through arm-progress-images. Use a fresh MGMT_RESULT.
The recorded run reused the pinned stock image in [versions](versions).
Linux must expose effective utilization clamps in each thread's sched
file and allow the requested values and CPU sets.

```sh
taskset -c 0,2,4,6 make GUEST_OS=none test-arm-tcg-util
cargo test --locked --offline -p xtask --test management -- --exact period::fixed::replay_util
```

Both profiles run QEMU Arm virt with one Cortex-A57 vCPU, multi-thread
TCG and the same stock worker budget. Only target QEMU gets uclampset,
with maximum 1024 and the indicated minimum. The manager and harness
use CPUs 0,2,4,6 and the target uses 8,10,12,14. No host policy changes.
The [reader](../../../../xtask/tests/management/period/fixed.rs) binds
the manager and target task masks and effective limits to snapshots
before submission and after inspection. These snapshots cannot establish
continuous scheduling or exclusive CPU use.

[Make exited 2](series.gz). Each trial exited 101 with six serial
replies, short progress over the 500 ms interval and a subsequent
read-only refusal. The fourth counter alone was below 4096 in every
case. Submission time includes SSH and excludes the later inspection.
The [management suite](management.gz) passed 82 tests with 102 ignored,
including replay of these failures and altered scheduler data.
[Host checks](host.gz) passed. No physical board or paired deployment
was tested here.
