# Arm admission with host CPU affinity controls

Two [fresh installations](../pair-resume/) missed the fourth progress
sample with CPU list 0,2,4,6,8,10,12,14. A subsequent install on 0-31
passed. The [first comparison](criteria.md) repeats those two masks
with fresh PC99 and Arm virt QEMU disk boots and separate SSH management
VMs. The [second comparison](target-criteria.md) changes only the Arm
emulator mask. These tests reuse the existing placement path on immutable
media. They do not re-run installation or reuse a saved pair journal.

## Method

* Use a single Arm Cortex-A57 TCG vCPU, the stock Microkit debug disk,
  worker budget 2000 µs every 10000 µs and its passive service. Read
  agentos.img from the pinned FAT partition and verify the payload pin.
  Keep the six serial exchanges, independent service counts, STOP and
  inspection, 500 ms progress interval and fourth sample floor of 4096.
  The paired PC workload requires the 32 calls, retirement, serial
  evidence and reconciliation. See [service evidence](../arm-service-progress/)
  and [disk comparison](../arm-release-disk/).
* The [launcher](../../../../mk/qualification.mk) uses taskset for the
  private trial. The [reader](../../../../xtask/tests/management/period/clock.rs)
  checks harness, emulator leader and TCG thread masks before and after,
  binds sampled task IDs and rejects CPU readings outside the requested
  mask. PC and managers inherit the harness mask. Their individual masks
  were not sampled. These are shared CPUs and no governor settings changed.
* Submission includes the SSH round trip and excludes later inspection.
  The host observation window between serial responses three and four
  is separate from manager elapsed time. See [clock caveats](../arm-disk-clock/).
  Polling can affect scheduling. A logical CPU frequency sample may describe
  idle time or unrelated work. No inference about physical Arm speed follows.

## Reproduction

Use Linux with the recorded logical CPU layout, readable cpuinfo_avg_freq,
KVM, mtools, QEMU, firmware and compact management inputs from
[the existing paired topology setup](../../jan01/arm-progress-topology/).
Use the pinned stock admission directory as MGMT_ARM, PC99_ADMIT_DISK
from the same setup and MGMT_DEPS for Linux managers. The following
commands must be run with both CPU sets available to the account.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
export MGMT_ARM PC99_ADMIT_DISK MGMT_DEPS
unset AOS_TEST_ADDRESS
lab=$(mktemp -d)
export ARM_PERIOD_OUT="$lab/images"
mkdir -p "$ARM_PERIOD_OUT/stock"
mcopy -i "$MGMT_ARM/port.raw@@1048576" ::agentos.img "$ARM_PERIOD_OUT/stock/port.img"
for run in live repeat target; do
  testname=test-arm-pair-affinity
  if test "$run" = target; then testname=test-arm-pair-cores; fi
  rc=0
  MGMT_RESULT="$lab/$run" make GUEST_OS=none "$testname" || rc=$?
  echo "$rc" >"$lab/$run/series.rc"
  jq 'del(.rows)' "$lab/$run/screen.json"
done
cargo test --locked --offline -p xtask --test management -- period::clock
```

Each command retains negative outcomes. Require a complete screen.json
and inspect every failed trial. The archive replay verifies the derived
rows, aggregate and exit status, rejects swapped masks and mutates
scheduler observations. The first series used a dedicated Make recipe.
The repeat used the shared recipe with identical order and masks.

## Results

Keep the launcher defaults. Each comparison failed the predeclared
screen. Make exited 2 for all three. Across the 24 jobs, 20 passed
and four were refused as short. Each refused job is retained with
its inspection refusal and serial replies.

| Series | Trial mask | Arm mask | Passes | Minimum fourth count | Longest submission ms |
|---|---|---|---:|---:|---:|
| [First](live/screen.json) | narrow | narrow | 3/4 | 3022 | 1170.970 |
| First | full | full | 3/4 | 2483 | 1140.499 |
| [Repeat](repeat/screen.json) | narrow | narrow | 4/4 | 5281 | 1130.003 |
| Repeat | full | full | 4/4 | 7052 | 1191.090 |
| [Target](cores/screen.json) | full | full | 4/4 | 7485 | 1082.935 |
| Target | full | 8,10 | 2/4 | 3112 | 1485.523 |

Full means CPUs 0–31. Narrow means CPUs 0,2,4,6,8,10,12,14. Both
narrow and full missed the floor in the first series. In the repeat,
full had a higher minimum and a longer worst submission. Limiting the
emulator alone to CPUs 8 and 10 missed all three criteria. All four
short jobs had upper-middle frequency samples around 1100 MHz. Three
other jobs passed with readings below 1200 MHz. That exploratory
observation does not justify a frequency filter or identify the cause.

[First log](series.gz) · [Repeat log](repeat.gz) · [Target log](target.gz)
· [Environment](versions) · [Replay](replay.gz) · [Management](management.gz)
· [Host](host.gz)

The clock suite replayed all three series and the previous release
comparison. The management binary passed 96 tests with 126 ignored.
Run `cargo test --locked --offline -p xtask --test management` and
`make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"`.
The host suite passed. No target OS change, physical test or installation
reliability claim is included.
