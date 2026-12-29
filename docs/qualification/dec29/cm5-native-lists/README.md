# Pinned v4 admission after native recovery

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Operator guide](../../../../tools/cm5-pool/README.md#require-v4-and-pinned-policy-on-the-native-gateway) ·
[Criteria and revised numbering](criteria.txt) · [Tools](versions)

## Authority and state

The Linux gateway built by `build-cm5-pinned-gateway` requires v4
completion and synchronized revocation lists. It rejects a missing
policy selector before launching etcdctl. The existing quorum client
compares the exact signed-list digests and unused start key in the
same transaction. It computes the digests from validated snapshots.
The local marker cannot supply a substitute hash.

On one trusted Linux host the test uses three local mTLS etcd voters,
six Linux gateways, six AArch64 seL4 QEMU virt boards and disposable
link keys. The coordinator dies after a durable save before credit.
After all original processes exit the job travels through tmpfs to
a fresh directory, while policy remains separate. The issuer knows
which DER bytes it provided. Never derive its expectations solely from
a machine requesting admission.

| Phase | Restored operator / received | Grant operator / received | Coordinator distribution |
|---|---|---|---|
| Initial | 1 / 1 | 1 / 1 | 3 |
| Replacement | 1 / 3 | 2 / 3 | 4 |

The replacement reads the previous local state, applies the operator's
revision 2 and starts with received revision 3. Each of six maps requires
all six acknowledgements for revision 4. The live supervisor checks the
two resulting files on every worker and the coordinator's persisted
floor. Replay checks the four signed lists against the archived test CA,
job-bound floors, worker pins, signed frames and map ordering. It cannot
prove key custody, freshness or an etcd transaction from a log alone.

### Denials

* Valid but stale operator 1 with delivery 3 and operator 2 with stale
  delivery 2 each failed the worker transaction. Neither stale pair
  violates the worker's local revision ordering.
* Removing the lists selector or disabling completion failed locally.
  A listening Unix socket detected any board connection from each probe.
* Coordinator revision 3 against a new grant for 4 failed before
  listen. Omitting its selector also failed. All seven start keys were
  still absent before the correct launch.

The [early run](sparse.gz) used the old gateway with pinned issuer
values. The [first strict run](parked.gz) changed binaries during
recovery and [failed on a saved tile](changed-binary/root.log).
The workload profile covers the coordinator and worker binaries.
The corrected fixture uses the same coordinator and six explicit
worker pins across epochs. Both use pinned admission. Only the
separate coordinator-cut binary includes the crash point. The
[standalone gateway](versions) was compared byte for byte with both
trials' worker binaries. Its [strings](pinned-strings) omit the
old stop, padding and previous-boot switches. Signed link probes
and the exclusive first-packet capture remain lab features.

## Reproduce

Use the [native prerequisites](../../dec28/cm5-quorum-confirm/#reproduction)
and [transfer setup](../cm5-native-transfer/#reproduce). Keep each
working directory private, serialize the trials and retain the logs.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
make GUEST_OS=none build-cm5-pinned-gateway CM5_AUTH=1 CM5_LAB="$(mktemp -d)"
for count in 23 24
do
    timeout -k 10 620 taskset -c 0-23 make -j6 GUEST_OS=none qualification-cm5-native-lists \
        CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP=6 CM5_RESTART_AFTER="$count"
done
make GUEST_OS=none qualification-cm5-native-lists-replay
make GUEST_OS=none qualification-cm5-native-transfer-replay qualification-cm5-quorum-confirm-replay \
    qualification-cm5-retire-replay qualification-cm5-retire-policy-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo fmt -p xtask -- --check
```

## Results

| Live run | Saved of 144 | Transferred bytes each way | Replacement executions | Resume launch to coordinator exit |
|---|---:|---:|---:|---:|
| [Sparse](parked-final.gz) | 143 | 59,788 | 1 | 18,674 ms |
| [Full](cached-final.gz) | 144 | 60,200 | 0 | 21,395 ms |

Each run checked the 2,303-point stencil, six final confirmations, zero
retries, 24 distinct public keys across both epochs, and refusal to
reuse a spent start. The [archive](recovery.tar.gz) contains both
quorum logs, public verification material, tiles and captured frames.
These single samples include startup and protocol work. They measure
neither guest pause nor end-to-end outage.

[Replay](replay.gz) and [sanitized C replay](sanitized.gz) passed.
In separate copies of cached, editing the [worker pin](challenge-pin.gz),
substituting parked's [third DER](challenge-crl.gz), replacing the
[fourth floor with the third](challenge-floor.gz) or changing worker
zero's [restored delivery to 2](challenge-stale.gz) each failed replay
with status 101. The [unmodified control](challenge-clean.gz) passed.
[Earlier archive regressions](regress-final.gz) passed too.

Additional checks for the C replay and the existing transfer profile

```sh
make GUEST_OS=none CC=clang CM5_REPLAY_FLAGS='-fsanitize=address,undefined -fno-sanitize-recover=all' \
    qualification-cm5-native-lists-replay
timeout -k 10 620 taskset -c 0-23 make -j6 GUEST_OS=none qualification-cm5-native-transfer \
    CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP=6 CM5_RESTART_AFTER=23
```

The host controls process death, clocks, logs, files and network
endpoints. Physical CM5, VideoCore, DMA containment, hostile remote
host fencing and VM migration remain outside this experiment. It
adds no seL4 proof claim. No kernel or PD changed. The prior full
gate's serial receive deadline remains unresolved. This run covers
the hosted gateway and qualification suite only.

[Existing transfer](legacy.gz) passed with six confirmed completions.
[Host suite](host-final.gz) passed including 657 focused xtask tests
with 132 ignored. The live qualification targets run separately.
