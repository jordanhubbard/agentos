# Child Yield with an aligned trace writer

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Source and tools](versions) · [UTC launches](launches) ·
[Arm captures](paired/) · [Replay code](../../../../xtask/src/qualification/trace_cursor.rs)

## Experiment

An earlier [post-completion Yield trial](../../dec28/trace-yield-space/)
passed both batch limits three times but missed direct costs. The
[odd-address writer](../trace-even-span/) passed both direct limits
twice but missed batch costs. The [lab patch](candidate.patch.gz)
combines them. A cooperating child signals once and then yields in
a loop on generations 1 through 100. No new cap, extra CPU budget,
service or IRQ is involved. Yield does not enforce cooperation.
See the [child code](child.asm.gz) at 0x400114 and [requester](parent.asm.gz)
from yp-1. The same mapped collector can inspect in-progress decisions
before publication. It must observe the release cursor before consuming.
Generation zero still attempts the withheld mapping.

Each generation retains one 19-byte direct record, the 75-byte batch
of 64 ordered decisions, separate releases, one shared signal, pool
pressure and the one-second drain deadline. The writer peels a byte
before nine aligned pairs and falls back to ordinary append on wrap.
A single Cortex-A57 vCPU on QEMU Arm virt TCG used the 62.5 MHz
guest clock. Descheduling and other host load affect observations.
Host builds and replay checks ran on separate CPU affinities during
some boots. No inference about physical CPU cycles follows.

## Direct IPC analysis

The first pair follows channel setup and denials. For each arm,
cap its first IPC duration at the median of its 49 subsequent odd
generations, which have the same execution order. Retain the post-IPC
work and every other observation. The paired cap can lower the plain
p99 too. A separate optimistic calculation changes only the first
traced IPC to one tick, leaving the plain baseline fixed. Neither
model contributes to the pass count.

The cutoff calculation asks how slow an IPC must be to qualify for
a hypothetical intervention. Give every eligible traced IPC a duration
of one tick, keeping post-return time and plain costs fixed. Search
for the highest inclusive threshold at which both direct limits pass.
Lowering the threshold can only decrease traced ranks. Ties are
included together. A threshold below 1,562,500 ticks means even this
optimistic change restricted to calls of at least 25 ms would fail.
This says nothing about which delay was due to the scheduler.

The historical group contains the three numbered stock controls
from each of [phase](../../dec28/trace-phase/),
[collector refills](../../dec28/trace-collector-refills/),
[requester cross](../../dec28/trace-requester-cross/),
[decision mask](../../dec28/trace-decision-mask/) and
[even span](../trace-even-span/). All 15 match the current stock
loader and image. The [historical replay](cutoff.gz) found three
direct p99 misses. All three persisted with a one-tick first traced
IPC. Capping both arms caused one additional miss. Nine controls
missed at least one direct limit. Three of those required changing
calls shorter than 25 ms under the cutoff model. These controls
are diagnostic only and stay outside the new cost screen.

## Reproduce

Use a clean disposable checkout on Linux at this evidence revision
with [paired prerequisites](../../dec24/trace-paired/#procedures)
and the SDK in versions. Run from the root. Adjust taskset for the
host and record any changes. The replay pins the archived loader and
images. Other build inputs can produce different hashes.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp SEL4_SDK="$MICROKIT_SDK"
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH SCHED_WORK
w=$(mktemp -d)
mkdir "$w/paired"
gzip -dc docs/qualification/dec29/trace-yield-peel/candidate.patch.gz >"$w/trial.patch"
active=no
restore_trial() {
  if test "$active" = yes; then
    git apply -R "$w/trial.patch"
    active=no
  fi
}
trap restore_trial EXIT
for n in stock-1 yp-1 yp-2 stock-2 stock-3 yp-3 yp-rx restore; do
  case "$n" in
    yp-1|yp-3) git apply "$w/trial.patch"; active=yes ;;
    stock-2|restore) restore_trial ;;
  esac
  target=test-trace-paired
  if test "$n" = yp-rx; then target=test-serial-rx-pressure; fi
  stem="$w/paired/$n"
  rc=0
  /usr/bin/timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$w/run.log" 2>&1 || rc=$?
  echo "$rc" >"$stem.rc"
  gzip -nc "$w/run.log" >"$stem.log.gz"
  sha256sum _build/qemu_virt_aarch64/agentos.img >"$stem.sha256"
  test "$rc" = 0 || exit "$rc"
done
make GUEST_OS=none qualification-trace-yield-peel-replay SCHED_WORK="$w"
make GUEST_OS=none qualification-trace-yield-peel-screen SCHED_WORK="$w"
```

Omit SCHED_WORK for archived results. The second command fails if
any candidate misses any threshold. Run independent regressions with
the patch reversed.

```sh
make GUEST_OS=none test-trace-even-span BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none qualification-trace-cursor-replay qualification-trace-yield-space-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo test --locked --offline -p xtask --lib
cargo fmt -p xtask -- --check
```

## Ordinary results

Values are percent median rate loss / percent p99 growth relative to
that boot's plain arm. Negative numbers favor tracing. Every scope
must be strictly below 5 / 10 on each of three candidates. Each
result uses all 100 generations. The extreme yp-3 direct ratio is
retained.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| stock-1 | 4.35 / -92.65 | 49.40 / 26.18 | 48.88 / 25.18 |
| yp-1 | -13.05 / 0.25 | 49.35 / 24.91 | 49.17 / 25.04 |
| yp-2 | 3.73 / 13.04 | 6.56 / 22.69 | 7.46 / 22.80 |
| stock-2 | 3.01 / -2.17 | 3.67 / 51.05 | 3.31 / 51.12 |
| stock-3 | -7.64 / -0.38 | -0.22 / 23.74 | -0.63 / 23.69 |
| yp-3 | 2.93 / 5823.70 | 44.84 / 33.34 | 44.89 / 33.29 |

The [replay](replay.gz) verified the six ordinary boots, sustained
RX (41,608 bytes, 1,300 rejections and four TX checkpoints), and
the matching stock restoration. The [cost screen](screen.gz)
returned Make status 2 with 0/3 passing in each group. Keep stock.
No promotion to the 30-boot test.

Both direct p99 failures were already present at IPC return. On yp-2
generations 1 and 8 crossed the limit. A one-tick first traced IPC
alone would clear it, but capping both arms lowers the plain p99 to
48,661 ticks and still misses. On yp-3 generations 1, 28 and 64
crossed by return. The direct p99 at generation 64 was 2,392,049
ticks including 2,391,950 through IPC return. With generation 1 alone
shortened, p99 remains 57,572 against a baseline of 40,381. Even
giving all traced IPCs of at least 25 ms a one-tick duration would
leave a miss. The cutoff for that trial is 57,478 ticks (0.920 ms).
Further work should include sub-millisecond IPC delays under pressure.

[Ring checks](ring.gz), [earlier replays](prior.gz), [host checks](host.gz)
and [library tests](library.gz) passed (656 library passes, 122 ignored).
The [duplicate challenge](duplicate.gz) replaced stock-2.log.gz with
stock-1.log.gz in a scratch copy of the stock group and reran replay
with SCHED_WORK pointing at the scratch root. It rejected the duplicate
guest timing series. The patch was reversed. This is an offline analysis
and private QEMU experiment. No release, full OS gate or board result.
