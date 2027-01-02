# Recovering an unstarted replacement

[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Issuer procedure](../../../../tools/cm5-pool/README.md#a-second-or-later-coordinator-loss)

The old CLI [rejected](before.gz) the [request](request.json) before
producing a transaction. With an omitted coordinator flag the issuer
requires version one for that coordinator, even for a zero worker mask.
A replacement can be committed and then never launched. The next
transfer now supports precisely that case after independent fencing.

The new history entry requires explicit false and zero. The original
reservation must still have all seven starts. Bind the observations to
the transition **out** of the unused allocation so its already committed
ID stays unchanged. Require the same checkpoint, a fresh successor epoch
and all seven absent keys in the atomic comparison. Keep old encodings
for started allocations. [CLI tests](cli.gz) cover all 64 existing
worker masks, distinct identity, omitted fields, impossible combinations,
later transfers and changed checkpoints. [Host tests](host.gz) passed
including 727 library tests with 203 ignored.

## Live runs

The [pilot](pilot-quorum.gz) passed. The [partial regression](partial-quorum.gz)
booted 15 workers across three launches. Its [false absence claim](hidden-starts.txn.gz)
[failed](hidden-starts.log.gz) with the coordinator and three workers
already recorded. The correct transfer succeeded.

An [overlapping run](overlap.gz) failed before crash injection. The
[coordinator](overlap-coordinator.log) reported an active job. Both
[requests](overlap-reservation.json) used the [same job](partial-reservation.json)
in one Linux network namespace despite distinct directories and voters.
Run serially to preserve the local job claim. No timeout or lock changed.

The [isolated rerun](solo-quorum.gz) passed in 41.88 s. The original
coordinator died after 36 of 48 tiles. After checkpoint transfer we
committed a replacement without launching it, fenced it, then committed
a [new allocation](final/unstarted.json). The quorum rejected a stale
fence, invented starts, substituted input history, replay and obsolete
retirement. The [new coordinator](final/resume/coordinator.gz) restored
24 CPU and 12 compute tiles, dispatched only the remaining 12, verified
both 196608-pixel outputs and received all six finish confirmations.
Across 12 boots retirement left 14 starts and zero holds. Observed
crash to coordinator exit was 21.813 s including fault probes. This
measures recovery with recomputation, not live migration downtime.

The built CLI reproduced the archived transaction bytes with this check
from the repository root in Bash (default build path).

```bash
set -eo pipefail
r=docs/qualification/jan01/cm5-unstarted/final
for pair in resume:replace-unstarted inspect-resumed:inspect-replacement retire-resumed:retire-resumed; do
    _build/cargo/debug/agentos-cm5-reserve "${pair%:*}" < "$r/unstarted.json" |
        cmp - <(gzip -dc "$r/${pair#*:}.txn.gz")
done
```

## Reproduce

Use [mixed fleet prerequisites](../../dec31/cm5-atomic/#reproduce).
Keep private credentials in separate scratch directories. Use separate
filesystems for /var/tmp and /dev/shm.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
make GUEST_OS=none test-cm5-reserve
make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
for mode in partial unstarted; do
    /usr/bin/timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
        "qualification-cm5-fleet-restart-$mode" CM5_LAB="$(mktemp -d)"
done
```

The three TLS etcd voters and six mixed x86-64 and Arm64 Linux QEMU
workers share one host. The lab uses software Vulkan, controlled process
teardown and a trusted fence writer. A missing start key cannot establish
physical exclusion. Quorum rollback, malicious administrators, physical
fencing, native seL4 isolation, VideoCore and DMA remain outside this test.
