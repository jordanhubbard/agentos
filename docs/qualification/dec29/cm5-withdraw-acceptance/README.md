# Withdrawal during tile acceptance

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Trust boundary](../../../TCB.md) · [Harness](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs)

## Reproduce

Use the [mixed fleet setup](../../dec28/cm5-fleet-vulkan/#run) including
the cross compiler, kernels, etcd clients, MPICH and Mesa. Use one
private host with KVM and CPUs 0 through 23 available. Keep the keys
and initramfs private and run the QEMU cases sequentially. To reproduce
the original failure apply the decompressed [baseline patch](baseline.patch.gz)
to the base commit and run accept-vulkan. That patch changes only the
harness and the coordinator's test-only stop point.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp
for scenario in accept-vulkan accept-cpu publish-revoke distribute-revoke publish-refresh; do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
    "qualification-cm5-fleet-$scenario" CM5_LAB="$(mktemp -d)"
done
for scenario in revoke expiry deadlines; do
  timeout -k 10 480 taskset -c 0-23 make GUEST_OS=none \
    "test-cm5-$scenario" CM5_LAB="$(mktemp -d)"
done
timeout -k 10 480 taskset -c 0-23 env ASAN_OPTIONS=detect_leaks=0 \
  make GUEST_OS=none test-cm5-revoke CM5_LAB="$(mktemp -d)" \
  CM5_NET_CC="gcc -std=c11 -Wall -Wextra -Werror -O2 -fopenmp -fsanitize=address,undefined -fno-sanitize-recover=all -fno-pie -no-pie"
make test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo test --locked --offline -p xtask --lib
cargo fmt -p xtask -- --check
```

## Acceptance boundary

One Linux host ran three QEMU Arm virt TCG and three x86 q35 KVM
Linux workers with three local etcd voters. Only the coordinator
used the test pause. It checked the worker's reply and independently
verified the tile before stopping. The harness checked the job-bound
revision 17, recorded the roster and saved tiles by map and offset,
atomically replaced the coordinator's signed list with revision 21
revoking worker zero, and resumed the coordinator. Slot zero had
returned offset zero. That tile must be absent from the active map
both before and after withdrawal. The number of tiles already saved
by other workers depends on scheduling.

On the base, acceptance was denied but the guest harness hit its 45 s
deadline (63.25 s overall). A relay may keep a guest waiting even after
the coordinator exits. Failed session checks now attempt one nonblocking
TLS shutdown per connected worker. This does not ensure remote termination
on a broken link. Work already executed on a device cannot be recalled.

| Scenario | Test elapsed | Saved tiles | Published maps |
| --- | ---: | ---: | ---: |
| accept-cpu | 17.35 s | 3 CPU | 0 |
| accept-vulkan | 17.79 s | 24 CPU and 20 software Vulkan | 1 CPU |

Each denial consumed all six starts. The coordinator and six guests
exited 2. The on-disk revision matched the issuer list, job and checksum
with no pending record. The roster and all earlier tile bytes matched
their pre-withdrawal digest. The .files records contain final hashes
and the stored revision. Run logs and individual guest and coordinator
logs are gzip compressed. The .rc files preserve command exit status.

## Finish boundary

The unconfirmed finish loop releases each TLS session before checking
the next worker. A failed write of an updated policy record can also
cause a shutdown walk. Clearing the peer table entry before freeing
the TLS handle avoids revisiting a released session. The two native
Linux crl-between cases stop the coordinator after releasing slot
zero. One blocks the pending revision path and supplies a fresh list.
The other supplies a signed withdrawal of the coordinator. Nine maps
were already verified. Worker zero exited 0, the other five exited 2,
and the coordinator exited 2 without a successful session summary.
The write collision preserved the previous policy bytes and obstruction.

No physical CM5, VideoCore, DMA, seL4 enforcement or cross-host
fencing claim follows from these hosted tests.

The earlier publication and distribution controls passed. A valid
refresh verified both maps with 24 matching dispatches and no retries.
All 102 host revocation cases passed in ordinary and ASan/UBSan runs.
Leak detection was disabled. All eight expiry and three deadline tests,
test-host and formatting passed. The library run passed 652 tests with
116 ignored. Five of those ignored fleet tests ran individually above.
