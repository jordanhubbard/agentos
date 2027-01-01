# Revocation persistence failures with six workers

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Inputs](versions) ·
[Trust](../../../TCB.md) · [Harness](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs)

## Reproduce

Use the [mixed Vulkan setup](../cm5-fleet-vulkan/#run) including the
cross toolchain, guest kernels, etcd clients and Mesa. Run one fleet
test at a time in a Linux network namespace with no competing job.
To reproduce the original failure separately, apply the decompressed
[baseline test patch](baseline.patch.gz) with git apply at the base
commit and run only policy-rename.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp
for scenario in policy-rename policy-pending roster-collision vulkan; do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
    "qualification-cm5-fleet-$scenario" CM5_LAB="$(mktemp -d)"
done
for scenario in revoke jobs; do
  timeout -k 10 480 taskset -c 0-23 make GUEST_OS=none \
    "test-cm5-$scenario" CM5_LAB="$(mktemp -d)"
done
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none policy-check
cargo test --locked --offline -p xtask --lib
cargo fmt -p xtask -- --check
```

## Observations

One host ran three QEMU Arm virt TCG and three x86 q35 KVM Linux
workers behind relays with three local etcd voters. The harness
obstructs a policy path after listen, before booting workers.
On the base all six joined, the coordinator exited on rename and
the harness hit its 45 s deadline (57.64 s test). See baseline.gz,
the coordinator and guest logs and the directory listing in baseline.files.

| Scenario | Test elapsed | Outcome |
| --- | ---: | --- |
| policy-rename | 15.54 s | EISDIR, empty target directory preserved, complete pending revision 17 checked against job and signed list |
| policy-pending | 15.57 s | EEXIST, original marker alone preserved |
| roster-collision | 16.24 s | existing roster preserved |

Both policy refusals consumed six one-use starts. The coordinator and
all six workers exited 2 before policy distribution, probing or dispatch.
Neither case published a roster. Timings include guest startup.
Each compressed run log has a matching Make status in .rc. The two
compile logs and revoke.gz preserve a misplaced host test injection
caught by the compiler while preparing the controls. Use the final
runs for those results.

The normal Vulkan control verified two maps with 24 matching dispatches
and credits, six distinct boots and zero retries in 19.79 s. The live
refresh test (crl-policy-write) used six native Linux worker processes.
The test paused the coordinator after verifying slot zero's first reply,
created a directory at the pending path and installed a newer signed
list. The coordinator and six workers exited 2. The previous 72 bytes
remained identical, the obstruction survived and no map was published.
Host tests, job checks, policy checks and formatting passed. The xtask
library run passed 651 tests with 109 ignored.

TLS shutdown is attempted once per connected socket. A stalled relay
or broken transport can still require a deadline. The test assumes
trusted local storage and exercises create and rename collisions.
Directory sync failure, power loss, physical CM5 GPU execution, DMA
containment and seL4 enforcement remain outside this evidence.
