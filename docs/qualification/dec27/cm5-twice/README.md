# Recovery from two native coordinator crashes

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Versions](versions.txt) · [Trust model](../../../TCB.md)

Three six-board CPU jobs completed after two coordinator SIGKILLs
each. On one Linux host, three mTLS etcd voters authorized one start
per epoch. Each start used six Linux gateways and six AArch64 virt
QEMU boards running seL4. Each job ran six maps on 2,303 points.
Every map has 23 tiles of 96 points and a final tile of 95.

| Map and cumulative saves | First mask | Second mask | First saved overall | Added | Final executions | Final launcher ms |
|---|---|---|---:|---:|---:|---:|
| [5, 12 then 20](5-12-20/) | 004ffb | 0fffff | 108 | 8 | 28 | 19620 |
| [6, 23 then 24](6-23-24/) | dfffff | ffffff | 143 | 1 | 0 | 6376 |
| [1, 1 then 7](1-1-7/) | 000004 | 0000fd | 1 | 6 | 137 | 30638 |

Final launcher time ends at coordinator exit. It excludes earlier
epochs, failure detection, fencing and grant rotation. Each trial
verified 36 distinct public keys and three independent start nonces.
The gateway, launcher and loader digests matched between trials. The
agentos.img digests varied. Each trial checked its own hashes again
after completion. This provides no cross-build reproducibility claim.

## What was exercised

The [Rust issuer](../../../../xtask/src/qualification/quorum/cm5.rs)
requires the [launcher](../../../../tools/cm5-pool/test_native_pool.c)
to wait for each dead coordinator, six gateways and six boards before
transferring private state. The first attempt before a resume grant,
the spent grant after the second crash and the final grant reuse all
failed before board launch. Each retained the job and policy bytes.
An unchanged first checkpoint plus verified, disjoint additions
is required before issuing the third grant. The third run verifies
all 144 saved or executed ranges and the final map sums.

On map five the first board at slot 2 executed offset 192. Its gateway
stopped before delivering the result. The second epoch recomputed it
on board 0. On map six the second epoch saved offset 2016 before
dying. All six final boards remained parked. The coordinator verified
the complete job from disk. Repeated computation of uncredited pure
work is possible. This is a qualification change for the existing CPU
pool. It does not establish physical fencing, issuer recovery, arbitrary
failure timing, power-loss durability, VideoCore access or DMA isolation.

## Reproduction

Use the [lab setup](../../../../tools/cm5-pool/README.md#quorum-admission-before-native-qemu-boot)
and a fresh private directory on a filesystem supporting O_TMPFILE.
Keep generated credentials private. For each table row set map,
first and second to its map number and two cumulative counts.

    timeout -k 20 700 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart \
      CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP="$map" CM5_RESTART_AFTER="$first" CM5_RESTART_AGAIN="$second"
    make GUEST_OS=none qualification-cm5-native-twice-replay

The [offline replay](replay.log) checks each epoch in sequence against
the recorded public keys. Tile files in the two replay directories
are reconstructed from the final files and the recorded masks. The live
issuer compared the actual snapshots in memory. Replay cannot prove
process death or quorum decisions. Each trial rejected a same-count
substitution of a newly added tile for an old one and a changed byte
in a newly saved tile. The six failure lines are intentional. An
[intermediate replay](in-progress.log) stopped when the second archive
was still absent.

The [single-crash regression](single.log.gz) used map six after 22
saves with CM5_RESTART_AGAIN unset. The replacement executed two tiles.
[Invalid second counts](invalid.log.gz) 0, 10, 12, 013, 25 and 20x
failed before setup with map five and first count 12 under

    cargo test --offline -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::quorum::cm5::native_restart

## Regressions

[Host](host.log.gz), [Rust](rust.log.gz), [policy and historical replays](policy.log.gz)
and formatting passed. The [quorum race](quorum.log.gz), five
[authenticated cases](auth.log.gz), two [Ethernet](ethernet.log.gz)
and two [UART](pool.log.gz) cases passed. The [OS gate](gate.log.gz)
reported 27 AArch64, ten x86-64 and ten RISC-V passes.

    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 20-27 cargo test --locked --offline -p xtask
    cargo fmt -p xtask -- --check
    make GUEST_OS=none test-cm5-link-ranges policy-check qualification-cm5-native-quorum-replay \
      qualification-cm5-native-restart-replay qualification-cm5-native-later-replay \
      qualification-cm5-native-sparse-replay qualification-cm5-unacked-replay \
      qualification-cm5-idle-replay qualification-cm5-padding-replay \
      qualification-cm5-ranges-replay qualification-cm5-parent-ranges-replay
    for scenario in quorum auth ethernet pool
    do
      timeout -k 20 700 taskset -c 0-15 make -j6 GUEST_OS=none \
        "qualification-cm5-native-$scenario" CM5_LAB="$(mktemp -d)" || exit 1
    done
    timeout -k 30 2000 taskset -c 0-15 make gate
