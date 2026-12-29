# Stop the hosted pool on damaged recovery data or failed enrollment

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) · [Acceptance](criteria.txt) · [Base](base) · [Toolchain and hashes](versions) · [Trust model](../../../TCB.md)

The mixed lab has three Arm virt TCG and three x86 q35 KVM Linux guests
on one host with software Vulkan, TLS and three local etcd voters. Each
worker consumes an independent one-use start. These results cover the
hosted supervisor and relay. They establish neither physical CM5 nor
seL4 device isolation. Durations include lab startup.

## Restore

The harness creates a 32,800-byte private zero-filled compute tile at
offset zero after the coordinator listens and before workers start.
This injects damage during a fresh job. The host network cases exercise
actual restart. To replay the [baseline](baseline.gz), apply the
decompressed [harness patch](baseline.patch.gz) with git apply in a
disposable checkout of the base and run the restore-abort target.

The original coordinator rejected the digest after the second policy
but no guest logged exit before the 45 s deadline. The [first correction](fixed.gz)
failed the observer check. The workers recorded map 1 as the last work
request even though they applied the map 2 policy. Generation advances
on a request, so the corrected check requires both policies, stream loss
after map 1, no compute dispatch and status 2 for every guest.

The [repeat](strict.gz) passed in 16.85 s. The [combined fix](restore-abort-final.gz)
passed in 18.22 s. The [coordinator](restore-abort-final-coordinator.gz)
rejected the digest before credit or publication. All 24 CPU records,
the roster and the injected record [remained](restore-abort-final.files).
[CPU payload hashes](pixels.sha256) match across all four runs after
removing the 32-byte job-specific digest from each CPU tile and
concatenating the payloads in ascending offset order. Guest logs have
the run prefix and arm or x86 suffix.

## Enrollment

Running [normal](normal.gz) and [file limit](limit.gz) controls
concurrently with the restore test exposed a separate path. These
labs use independent directories and the same job ID. Both losing
coordinators [rejected](normal-coordinator.gz) the [claim](limit-coordinator.gz)
after all six joins. Both tests timed out waiting for guest shutdown.
The standalone [normal control](healthy.gz) passed. The new test holds
the identical Linux abstract socket name and checks that a second
bind still fails after the losing coordinator exits. No cross-host
fencing follows from this namespace-local claim. Grants can already
be consumed. Shutdown remains best effort. Policy persistence and
cryptographic library failures are outside these tests.

## Reproduction

Follow the [mixed guest setup](../cm5-fleet-vulkan/#run). Use a local
filesystem supporting O_TMPFILE. Run serially in a private test namespace
with no competing lab job. Each target gets new keys and its own directory.

```sh
umask 077
export TMPDIR=/var/tmp
for scenario in fleet-restore-abort fleet-job-busy fleet-roster-collision fleet-checkpoint-limit fleet-vulkan network
do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none "qualification-cm5-$scenario" CM5_LAB="$(mktemp -d)" || exit 1
done
make GUEST_OS=none test-cm5-jobs CM5_LAB="$(mktemp -d)"
make test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask --lib
make GUEST_OS=none policy-check
```

## Regression records

The [roster collision](roster-collision-final.gz) precreates the name
after listen. The [coordinator](roster-collision-final-coordinator.gz)
reported EEXIST. All six guests exited 2 without probing or dispatch,
and the [only file](roster-collision-final.files) still contained the
eight bytes reserved. The test took 16.64 s.

The [file limit](checkpoint-limit-final.gz) and [ordinary Vulkan run](vulkan-final.gz)
passed separately in 18.04 and 18.48 s respectively. The latter
verified both stages and credited all 24 compute dispatches without retry.
[Host network](network-final.gz) passed 36 cases including [damaged bytes](corrupt-final.gz),
[incorrect output with a matching digest](wrong-restored-final.gz)
and [successful recovery](resume-final.gz). All 18 [job scenarios](jobs-final.gz)
passed, as did [host tests](host-final.gz), [policy](policy-check.gz)
and formatting. The [library suite](library.gz) passed 649 with
104 ignored. The mixed cases above run separately from that suite.
The four failed Make runs have exit 2 in their rc files. Other run
prefixes record intermediate checks and repeats.

The [busy job](job-busy-final.gz) passed in 17.29 s. The [coordinator](job-busy-final-coordinator.gz)
rejected the competing job after six joins. All six workers exited 2
before policy, probes or dispatch. The losing directory was empty
and the name remained reserved.
