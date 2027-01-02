# Arm admission under explicit QEMU TCG thread modes

The [saved pair](../pair-ssh/) repeatedly fenced on short Arm progress.
The [store probe](../../jan01/arm-progress-stores/) saw variable elapsed
times on both sides of the service call. This experiment asks whether
switching QEMU's TCG threading mode helps on the same CPU sets. Both
arms use a single Cortex-A57 vCPU. The image is the original debug
[system](../../jan01/arm-progress-period/stock.system) with a 2000/10000 µs
worker budget and passive service. No plugin, second board, disk, changed
kernel or modified workload. Each manager and target is newly booted.

## Reproduce

Use the [fixed manager prerequisites](../../jan01/arm-fixed-manager/).
The host must allow both recorded masks. The Make target uses taskset
only for its own children. These are affinity masks, not exclusive cores.
The original run used a previously built stock image matching [both
digests](versions). For a fresh build set ARM_INPUTS to the pinned SDK
archive directory and MGMT_DEPS to the trusted Linux manager inputs.

```sh
umask 077
export MGMT_PROFILE=compact CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
lab=$(mktemp -d)
export ARM_PERIOD_OUT="$lab/images" MGMT_RESULT="$lab/live"
make GUEST_OS=none arm-progress-images
taskset -c 0,2,4,6 make GUEST_OS=none test-arm-tcg-threads
```

[Criteria](criteria.txt). The [reader](../../../../xtask/tests/management/period.rs)
requires the process argument vector read after readiness, including
the chosen accelerator, image loader, CPU and SMP count. It checks
the same target PID and TCG thread ID across submission, with the
expected Linux thread name and the [fixed task masks](../../../../xtask/tests/management/period/fixed.rs).
This establishes snapshots only. The six serial replies are compared
with the SSH result and an independent lookup. A short refusal stays
failed even if correctly explained by inspection. All eight rows are
required. The submission timer includes SSH and excludes the lookup.

## Results

[Eight fresh launches](series.gz) completed. [The comparison](live/screen.json)
failed with Make exit 2. Both modes passed three of four jobs.

| Mode | Fourth count in launch order | Minimum | Maximum submission ms |
|---|---|---:|---:|
| multi | 8693, 5254, 3166, 4581 | 3166 | 1202.676986 |
| single | 5710, 10131, 3088, 4401 | 3088 | 1240.388314 |

[Single trial 5](live/5-tcg-single/arm-submission.json) advanced 3048
and [multi trial 6](live/6-tcg-multi/arm-submission.json) advanced 3118.
These are the third-to-fourth deltas used for admission. Both missed
4096 after the full wait. The comparison's independent minimum statistic
uses absolute fourth counts. The fact that these misses are adjacent
does not establish a shared cause. Single mode also missed the minimum
and maximum comparisons. Leave the normal launch settings unchanged.
This direct-load test cannot predict paired boot behavior.

To replay from the archived records without launching VMs run

```sh
cargo test --locked --offline -p xtask --test management -- --exact period::replay_tcg_threads
```

The test recomputes the report and expected failure, then rejects altered
mode, thread name, target PID, accelerator, SMP count and loader arguments.
Local replay checks consistency. The files do not authenticate themselves.

The [management suite](management.gz) passed 80 with 102 ignored.
The [initial host run](host.gz) failed repository policy on eight
extensionless console captures. Those transcripts are now stored as
console.gz. The [host rerun](host2.gz) passed including policy and 766
focused library tests with 219 ignored. The replay test was added after
collection. No OS gate or hardware test was run.

    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)/host"
