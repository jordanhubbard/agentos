# Recover a v4 pool job and collect fresh completion replies

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Operator procedure](../../../../tools/cm5-pool/README.md#move-a-stopped-v4-quorum-job) ·
[Criteria](criteria.txt) · [Versions and hashes](versions)

The Linux tool retains the [v3 layout](../cm5-checkpoint-stream/)
with explicit v4 selection, magic `CM5Q4V01` and a v4 roster checksum
domain. Import checks the independent stream pin. Neither a pin nor a
checkpoint proves that a worker stopped. The supervisor killed the
coordinator during the second map, fenced the first fleet locally,
transferred the job to volatile tmpfs and launched six fresh guests
with new grants and [policy snapshots](../cm5-worker-lists/).
Both maps were verified in every v4 case.

| Serial and coordinator logs | Saved tiles | Bytes | New dispatches | Confirmed / missing masks | Exit | Crash observed to exit |
|---|---:|---:|---:|---:|---:|---:|
| [Partial](confirm/) | 36 | 1181104 | 12 | 63 / 0 | 0 | 20871 ms |
| [Full](complete/) | 48 | 1574704 | 0 | 63 / 0 | 0 | 20416 ms |
| [Lost reply](unconfirmed/) | 48 | 1574704 | 0 | 59 / 4 | 3 | 19802 ms |

The last run killed Arm slot 2 after verification and before the finish
challenge. The map status stayed zero. Callers must check process exit
and both masks. Timings include intentional rejection probes and guest
startup. These are individual recovery observations. No VM state moved.
One host ran three Arm virt TCG and three x86 q35 KVM Linux workers per
epoch with software Vulkan and three local mTLS etcd voters. Physical
VideoCore, remote fencing, durable destination storage and seL4 isolation
remain unqualified.

## Reproduce

Apply the [mixed lab setup](../../dec28/cm5-fleet-vulkan/#run) and
[transfer prerequisites](../cm5-checkpoint-stream/). Run serially.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp
for scenario in restart-confirm restart-transfer confirm-cut restart-unconfirmed restart-complete
do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none "qualification-cm5-fleet-$scenario" CM5_LAB="$(mktemp -d)"
done
cargo test --locked --offline -p xtask --bin agentos-checkpoint
cargo test --locked --offline -p xtask --lib archived_fleet_restart
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo fmt -p xtask -- --check
```

[Partial](restart-confirm-final.gz), [full](restart-complete-final.gz)
and [lost reply](restart-unconfirmed-final.gz) rejected wrong profiles,
truncation, corruption and overwrite. [v3 transfer](restart-transfer-final.gz)
and [interrupted finish](confirm-cut-final.gz) also passed. Use final
logs for comparisons. The first and early-complete runs preceded the
test pause. [CLI](cli-final.gz) passed all three tests. [Offline replay](archive.gz)
checked saved work, dispatch counts, refusal logs and acknowledgement
masks. [Host tests](host.gz) passed including 656 focused library passes
and 128 ignored. No OS gate was run for this hosted change.
