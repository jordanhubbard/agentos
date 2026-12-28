# Two coordinator losses in different CPU maps

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Versions](versions.txt) · [Trust model](../../../TCB.md)

All three jobs completed. Each used three coordinators in sequence,
three mTLS etcd voters and six fresh pairs of Linux gateways and seL4
Arm virt QEMU boards per epoch. One job has six stencil maps of 2,303
points, each divided into 24 tiles. Both coordinator deaths occurred
after a durable tile save and before the coordinator credited it.

Each cut below is map number / saves within that map. Added counts
only new durable tiles. The final column measures the last launcher
through coordinator exit, excluding both crashes and grant rotation.

| Cuts | First saved | Added | Final restored | Final executed | Final ms |
|---|---:|---:|---:|---:|---:|
| [5/12 then 6/4](5-12-6-4/) | 108 | 16 | 124 | 20 | 7700 |
| [2/24 then 3/1](2-24-3-1/) | 48 | 1 | 49 | 95 | 32098 |
| [1/3 then 6/23](1-3-6-23/) | 3 | 140 | 143 | 1 | 8206 |

In the first job, board 2 produced a signed reply for map five offset
192. Its gateway stopped before delivery. The second epoch recomputed
that tile on board 0. In the second job, the second epoch verified the
entire second map before scheduling map three. In the third job it
completed four intervening maps. Only one tile remained for epoch three.

## Authority and replay

The [issuer](../../../../xtask/src/qualification/quorum/cm5.rs) checks
the complete preceding snapshot byte for byte, all intervening ranges
and the exact number of additions. It uses the earlier map and mask to
bootstrap the second epoch. The second mask applies only to its own
map. The [launcher](../../../../tools/cm5-pool/test_native_pool.c)
checks the per-map restore counts and credits additions only after
checking signed exchanges, checkpoint payloads and independent results.
Each job checked 36 distinct public keys, three distinct start nonces,
old grant refusal and unchanged private state across denied launches.

The launcher waited for local children to exit before moving private
state. The issuer, voters and Linux storage stayed available. This lab
allows uncredited pure work to run again. It does not demonstrate host
power-loss survival, physical fencing, VideoCore execution or DMA
isolation. The gateway, launcher and loader digests matched across
trials. Board image digests differed across builds and each trial
rechecked its own images.

## Reproduction

Use the [native prerequisites](../../../../tools/cm5-pool/README.md#quorum-admission-before-native-qemu-boot).
Use fresh private directories outside the checkout. Keep credentials
and policy state private.

    for spec in '5 12 6/4' '2 24 3/1' '1 3 6/23'
    do
      set -- $spec
      timeout -k 20 700 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart \
        CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP="$1" CM5_RESTART_AFTER="$2" CM5_RESTART_AGAIN="$3" || exit 1
    done
    make GUEST_OS=none qualification-cm5-native-cross-replay

The [offline replay](replay.log) uses public captures and tile subsets
reconstructed from the final files using the masks. Only live execution
checked the actual intermediate snapshots, local fencing and quorum.
The six intentional rejection lines cover a different legal starting
map and a truncated new tile in each history, including a map-two tile
in the longest history.

[Invalid cuts](invalid.log) failed before lab creation. For each listed
value set CM5_RESTART_AGAIN with CM5_RESTART_MAP=2 and
CM5_RESTART_AFTER=5 and run

    cargo test --locked --offline -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::quorum::cm5::native_restart

[Host tests](host.log.gz), [Rust suite](rust.log.gz), formatting,
[policy and earlier captures](policy.log.gz) passed.

    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 20-27 cargo test --locked --offline -p xtask
    cargo fmt -p xtask --check
    make GUEST_OS=none policy-check qualification-cm5-native-restart-replay \
      qualification-cm5-native-later-replay qualification-cm5-native-sparse-replay \
      qualification-cm5-native-twice-replay

[One crash](single.log.gz) and [two in one map](twice.log.gz)
also passed on fresh boards. Run the live command above with CPU
mask 16-31, map six and count 22. Leave CM5_RESTART_AGAIN unset
for the first case and set it to 24 for the second. The final
coordinators executed two and zero tiles respectively.

The [local OS gate](gate.log.gz) passed 27 AArch64, ten x86-64 and
ten RISC-V checks with the four-board SDK. Only the Arm virt CPU
pool was exercised in the coordinator failure tests.

    timeout -k 30 2000 taskset -c 0-15 make gate
