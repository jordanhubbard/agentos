# Signed withdrawal on either side of CPU result publication

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions and binaries](versions) ·
[Trust](../../../TCB.md) · [Scenarios](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs)

## Setup

Follow the [mixed fleet setup](../cm5-fleet-vulkan/#run) including the
guest kernels, etcd clients, cross toolchain and Mesa. Use a private
Linux test host with KVM, CPUs 0 through 23 available and no competing
job in its network namespace. Run the fleets sequentially. Keep the lab
and keys private. The logs here omit keys and guest initramfs images.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp
for scenario in publish-revoke distribute-revoke publish-refresh policy-rename; do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
    "qualification-cm5-fleet-$scenario" CM5_LAB="$(mktemp -d)"
done
for scenario in revoke expiry; do
  timeout -k 10 480 taskset -c 0-23 make GUEST_OS=none \
    "test-cm5-$scenario" CM5_LAB="$(mktemp -d)"
done
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none policy-check
cargo test --locked --offline -p xtask --lib
cargo fmt -p xtask -- --check
```

## What changed

The baseline used [only the initial Make and Rust test changes](baseline.patch.gz)
on the base revision. Decompress and apply with git apply there to repeat
publish-revoke. The coordinator denied publication, but the harness hit
its 45 s guest deadline (63.19 s test). A TCP relay can keep a worker
waiting after process exit. On failed result authorization or rejection
of the signed list before distribution, the coordinator now attempts
one nonblocking TLS shutdown per connected worker before exiting 2.

Three Arm virt TCG and three x86 q35 KVM Linux guests ran on one host
with three local etcd voters. Only the coordinator used CM5_POOL_TEST.
The Rust harness waits for its SIGSTOP and confirms the exact stage,
original job-bound policy record, roster and 24 CPU tile lengths.
It replaces only the coordinator's list by atomic rename and resumes
the process. Final tests compare the roster and ordered tile digest
across the pause and process exit. They check the final revision,
list hash and job-bound checksum and require no pending write.

| Scenario | Test time | Observed publication |
| --- | ---: | --- |
| publish-revoke | 17.71 s | Revision 21 revoked worker zero before CPU publication. Zero maps |
| distribute-revoke | 15.29 s | Same withdrawal before map two. Only the verified CPU result |
| publish-refresh | 17.29 s | Revision 18 without withdrawal reached all six guests for map two. Both 196,608-pixel results verified, 24 Vulkan dispatches matched, no retries |

In both denials all six starts were consumed. The coordinator and six
workers exited 2. No guest received map two policy or dispatched compute.
The .files records contain final SHA-256 digests followed by the revision
number. The .gz files contain run output and individual guest and
coordinator logs. The .rc files record Make or Cargo status.

These runs establish behavior with the lab's relays and software Vulkan.
They give no guarantee of shutdown delivery on a partition. A worker
can still require a deadline. The coordinator can deny publication but
cannot recall executed work, undo a prior publication or prevent another
host using stale policy. No seL4, DMA or physical VideoCore claim follows.

The policy-rename control passed in 14.24 s. Final runs passed all
100 revocation and eight expiry cases, host tests, policy checks and
formatting. The final xtask library run passed 651 tests with 112
ignored. The three new ignored fleet cases ran individually above.
