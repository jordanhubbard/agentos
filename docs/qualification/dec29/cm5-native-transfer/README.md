# Offline transfer of native six-map checkpoints

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Tool versions and kernel](versions) ·
[Operator instructions](../../../../tools/cm5-pool/README.md#move-a-stopped-native-six-map-job)

## Live results

Six AArch64 seL4 QEMU virt boards ran a 2,303-point integer stencil.
The Linux supervisor killed the coordinator after saving the indicated
tile, reaped all boards and gateways, then transferred the job to
/dev/shm and back to a fresh directory. The original remained offline.
The two streams had identical SHA-256 digests in each run. The supervisor
moved the independent policy directory locally. Premature resume failed
before grant consumption. A new epoch started six replacement boards and
gateways. Reusing the spent grant failed.

| Capture | Tiles saved | Stream bytes | New executions | Signed retirements | Resume launch through coordinator exit |
|---|---:|---:|---:|---:|---:|
| [Full](full.gz) | 144 | 60,200 | 0 | 6 | 9,810 ms |
| [Sparse](sparse.gz) | 143 | 59,788 | 1 | 5 | 10,263 ms |

Slot zero completed the sparse run's final 95 words at offset 2208.
Both jobs verified all six maps with final sum 283081 and confirmed
mask 63, missing mask 0. Each trial used 24 distinct public link keys,
three local etcd voters and disposable credentials. Both directions
rejected a two-map import mode, truncation, payload damage and overwrite.
Timings include QEMU startup and exclude checkpoint transfer and fencing.

## Stream contract

On Linux select `--native-v4` for both operations. Offsets below are
decimal bytes. The [existing two-map formats](../cm5-confirm-transfer/)
retain their original tags, bitmap sizes and payloads.

| Offset | Encoding |
|---:|---|
| 0 | Eight ASCII bytes CM5N4V01 |
| 8 | 18 bitmap bytes, low bit first. Index = (map − 1) × 24 + offset / 96 |
| 26 | Six reserved bytes, all zero |
| 32 | 288-byte members.quorum.v4 record including checksum |
| 320 | Present tiles in increasing index order, no padding |

Each tile contains the saved 32-byte digest and 96 little-endian u32
results, except the last tile of **each** map which holds 95 results.
The maximum is 60,200 bytes. Extra entries, padding bits, invalid sizes,
wrong job IDs and wrong roster domains fail closed. The importer checks
the independently authenticated stream pin. Only the resumed coordinator
checks the workload-specific tile digests and results. Never infer the
workload from an empty v4 roster.

## Reproduce

Use the [native prerequisites](../../dec28/cm5-quorum-confirm/#reproduction).
Use a private local filesystem distinct from /dev/shm and serialize
launches for the same fixture.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
for count in 24 23
do
    timeout -k 10 600 taskset -c 0-23 make -j6 GUEST_OS=none \
        qualification-cm5-native-transfer CM5_LAB="$(mktemp -d)" \
        CM5_RESTART_MAP=6 CM5_RESTART_AFTER="$count"
done
cargo test --locked -p xtask --bin agentos-checkpoint
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-native-transfer-replay \
    qualification-cm5-retire-replay qualification-cm5-quorum-confirm-replay
make GUEST_OS=none CC=clang CM5_REPLAY_FLAGS='-fsanitize=address,undefined -fno-sanitize-recover=all' \
    qualification-cm5-native-transfer-replay
cargo fmt -p xtask -- --check
```

The [archive](recovery.tar.gz) includes both original job directories,
board and gateway logs, public keys, signed packets, image hashes and
coordinator records. [Replay](replay.gz) re-exports the saved bytes,
checks the two recorded directions and refusal flags, verifies the
signed exchanges and challenges altered masks and retirement signatures.
[CLI tests](cli.gz) exercise sparse boundaries across bitmap bytes,
reserved bits, wrong profiles and oversized tails. [Host tests](host.gz)
passed including 656 focused library tests and 129 ignored tests.

This is application recovery on one trusted host with volatile staging.
No live VM state, policy floor, keys or grants travel in the stream.
Linux controls all simulated machines, storage and link provisioning.
Physical fencing, host-loss survival, DMA containment, VideoCore execution
and native multi-machine performance remain untested.

## Regression and failure injection

The native replay also passed under [ASan and UBSan](sanitized.gz)
for the C verifier. To challenge the Rust reader, unpack the archive
into a private directory. Set CM5_TEST_LAB to that directory and
CM5_CHECKPOINT_TOOL to the absolute debug tool path. In cached/quorum.log
replace the first digit of each sha256 value with X, set tamper_rejected
to false, or remove the first record with devices. Restore the original
between trials. Use the verifier compiled by the replay Make target
as run in the extraction directory.

```sh
cargo test -p xtask --lib -- --exact --ignored --nocapture \
    cmd_test::qualification::quorum::cm5::native_transfer_replay
```

[Changed digest](challenge-pin.gz), [missing refusal](challenge-refusal.gz)
and [missing direction](challenge-missing.gz) each failed as intended
with Cargo exit 101. [Clean replay](challenge-clean.gz) passed.

The [v3](linux-transfer.gz) and [v4](linux-confirm.gz) mixed Linux
restart trials passed after the shared harness change. Follow the
[mixed guest setup](../cm5-confirm-transfer/#reproduce) and run
`qualification-cm5-fleet-restart-transfer` and
`qualification-cm5-fleet-restart-confirm` sequentially on CPUs 0–15.

## OS regression gate

[Gate log](gate.gz) exited 2 on test-serial-rx. The other targets
completed, including guest I/O, authority and image refusal probes,
capability lending, fault handling and two-guest network reconciliation.
The child-spawn and late-write tests individually passed their protocol
checks but lost 78.37% and 75.70% median throughput. The gate shared
the host with some Linux pool tests on other CPUs early in the run.

```sh
timeout -k 10 2250 taskset -c 24,26,28,30 make -k gate
timeout -k 10 580 taskset -c 24,26,28,30 make -j4 test-serial-rx QEMU_TEST_TIMEOUT=300
```

At generation 76, the direct trace, intervening plain batch and traced
batch through publication took 3,253, 22,124,477 and 37,558,726 guest
ticks. Including transitions, notification began at 59,687,300 ticks.
It returned at 62,690,679, past the unchanged 62,500,000 tick deadline.
The parent observed expiry before any wait-loop yields and finished
3.283 ms late. Optimizing the wait loop alone cannot recover this sample.
The original [trace cost issue](https://github.com/jordanhubbard/agentos/issues/492)
remains open.

The [isolated retry](rx-repeat.gz) also exited 2. At generation 22
the signal started at 66,202,626 ticks, already 59.24 ms late.
Even an instantaneous notification would have missed. Repeating the
same command on [CPUs 8,10,12,14](rx-prior.gz) passed the functional
deadline with a 448.18 ms maximum drain, but missed all three median
rate targets. Direct, batch and combined median rate losses were 5.73%,
47.32% and 47.17%. The respective p99 changes were −1.65%, +0.40%
and +2.03%. All three trace-images-v2 records matched byte for byte.
These runs cannot establish an affinity effect. No trace code, schedule
or deadline changed. The full gate remains failed.
