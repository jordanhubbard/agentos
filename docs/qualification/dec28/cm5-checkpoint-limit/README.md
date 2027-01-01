# Worker shutdown after a tile checkpoint failure

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) · [Criteria](criteria.txt) · [Base](base) · [Inputs](versions) · [Trust boundary](../../../TCB.md)

Three Arm virt TCG and three x86 q35 KVM Linux guests on one host
used separate one-use admissions, a local three-member etcd quorum and
software Vulkan probes. Only the coordinator had a 32,768-byte file limit.
The first CPU tile needs 8,192 words plus a 32-byte digest. This exercises
a real file limit without filling a volume.

## Results

* [Baseline](baseline.gz) failed with Make exit 2 after 57.44 s. The guest
  shutdown deadline expired at 45 s. The coordinator log ends with 24
  pending tiles. The timeout did not establish a termination signal.
* [First fix](fixed.gz) passed in 17.21 s. The [stricter repeat](strict.gz)
  passed in 17.60 s including launch. The [coordinator](strict-coordinator.gz)
  reported EFBIG and rejected slot 3, map 1, offset 24576, attempt 0.
  All six guests exited with status 2. No map received credit and no GPU
  work followed. Only the [roster](strict.files) remained. The slot varies
  with reply order. Guest logs have the run prefix and an arm or x86 suffix.
* [Normal](normal.gz) verified both stages with 24 of 24 dispatches credited.
  [VM loss](cut.gz) verified both with 24 credits from 25 dispatches and one retry.
* [Host network](network.gz) passed 36 scenarios. A separate 4096-byte
  [storage limit](storage.gz) stopped map 4. The [crash run](crash.gz)
  restored six tiles each for maps 1 through 3 and none for map 4.
  [Resume](resume.gz) finished all nine maps and verified 393210 words.
* [Host](host.gz), [policy](policy.gz) and formatting passed.
  [Library](lib.gz) passed 649 tests with 101 ignored.

The coordinator attempts TLS shutdown before exit. Delivery remains best
effort. A failure after linking can leave a visible tile with uncertain
directory durability. This test covers failure before linking. It does
not qualify physical CM5 devices, seL4 isolation or fencing.

## Reproduce

Use the [mixed lab setup](../cm5-fleet-vulkan/#run) and a filesystem
supporting O_TMPFILE. For the failing control in a disposable checkout of
the base, apply the decompressed [harness patch](baseline.patch.gz) with
git apply and run only the first scenario. For the corrected tree run

```sh
umask 077
export TMPDIR=/var/tmp
for scenario in fleet-checkpoint-limit fleet-vulkan fleet-cut network
do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none "qualification-cm5-$scenario" CM5_LAB="$(mktemp -d)" || exit 1
done
make test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask --lib
make GUEST_OS=none policy-check
```
