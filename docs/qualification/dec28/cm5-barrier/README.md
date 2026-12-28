# Recovery after a signed wrong result

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Source base and tool versions](versions.txt) ·
[Launcher and wire checks](../../../../tools/cm5-pool/test_native_pool.c) ·
[Issuer and policy checks](../../../../xtask/src/qualification/quorum/cm5.rs)

## What failed and what survived

One host ran three etcd voters, a Linux coordinator and six v3 Linux
gateways. Each gateway served a seL4 Arm virt board under QEMU TCG
(Cortex-A57, one vCPU, 2 GiB, CHILD_SPAWN_TEST=14). The [gateway
hash](images.sha256) matches the [ordinary bound control](../cm5-signed-value/bound-images.sha256).
Only the diagnostic board changes the last active byte before signing
slot 2's map 5 result at offset 192.

Both [first](quorum.log) and [repeat](repeat/quorum.log) runs ended
that worker's session. The other five completed map 5 with one retry.
The first 121 executions earned 120 distinct credits. All workers
acknowledged the first five policies. The coordinator refused map 6
because slot 2 was missing. No worker acknowledged its sixth policy.

After the launcher waited for all old processes, the issuer refused
early admission, renewed seven one-use grants and later refused reuse.
The two boots used 24 distinct public keys. The new cohort acknowledged
36 policies, restored five maps and ran 24 fresh tiles. The harness
checked all 144 tile results and compared the saved files byte for byte.
From resumed launch to coordinator exit took 17,450 ms and 9,282 ms.
These intervals exclude teardown and reauthorization.

## Reproduce

Use the [authenticated lab prerequisites](../../../../tools/cm5-pool/README.md),
[board setup](../../dec26/cm5-auth/) and [worker binding](../cm5-native-bind/).
Install etcd and etcdctl on PATH, export MICROKIT_SDK and populate the
locked Cargo cache. Choose an allowed CPU set on the host. Keep the
fault image in a disposable lab.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
lab=$(mktemp -d)
for tag in first repeat; do
    timeout -k 15 610 taskset -c 0-15 make -j6 GUEST_OS=none \
        qualification-cm5-native-barrier CM5_LAB="$lab/$tag"
done
CM5_RESTART_MAP=5 CM5_RESTART_AFTER=24 timeout -k 15 610 taskset -c 0-15 \
    make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$lab/ordinary"
make GUEST_OS=none qualification-cm5-native-barrier-replay
```

The first run's [cut](cut.tar.gz) and [resume](resume.tar.gz) archives
contain board and service logs, public keys, first packets and link
captures. The cut archive includes copies of the 120 preserved files
after the live equality check. [Refusals](refusals.tar.gz) record the
two denied launches. The repeat directory follows the same layout.
The Make logs are gzip files named after each run, with exit codes in
the corresponding rc files.

[Offline replay](final.log) trusts the repository's public keys and
[checkpoint hashes](checkpoints.sha256). It verifies signed exchanges,
stencil values, credit counts, key separation and policy ordering.
It rejects an altered tile, missing refusal, truncated packet, wrong
missing slot, premature result, partial policy advance and dropped
acknowledgement. Only live runs exercise admission and process teardown.
This evidence covers pure CPU jobs on one host. It leaves physical CM5,
VideoCore, DMA isolation, remote fencing and VM migration unqualified.

## Regression controls

The [ordinary crash](ordinary/quorum.log) killed the coordinator after
the same 120 saves. Recovery ran 24 tiles in 18,803 ms from resumed
launch to coordinator exit. The [host checks](host.gz) passed with
`cargo fmt -p xtask -- --check`, `make GUEST_OS=none policy-check`,
`make test-host BUILD_TMP_DIR="$(mktemp -d)"` and
`cargo test --locked --offline -p xtask` (696 passed, 96 ignored).
The [earlier replays](legacy.gz) passed with the following command.
Expected failures in these logs come from deliberately edited inputs.

```sh
make GUEST_OS=none qualification-cm5-signed-value-replay \
    qualification-cm5-native-restart-replay qualification-cm5-native-later-replay \
    qualification-cm5-native-sparse-replay
```

[Hosted replay](https://github.com/jordanhubbard/agentos/actions/runs/52361266344/job/161953541758)
failed at Cargo because a new checkout has no tracked Cargo.lock.
A fresh worktree with its own target directory [reproduced exit 2](clean-before.gz).
Allowing Cargo to create the local lock during the exact replay
[tested successfully](clean-after.gz) with the cached registry offline.
