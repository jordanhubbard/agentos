# Yield after child completion with one trace capacity check

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Tools and base commit](versions) ·
[Boots](paired/) · [Final launch order](order.txt)

## Decision

Keep stock. Every unmarked candidate passed both batch and combined
limits. All three missed at least one direct limit. One stock run
passed all six. No new 30-boot campaign was warranted.

Each cell gives median rate loss / p99 latency increase in percent
relative to that boot's plain arm. Limits are strictly below 5 / 10.
Negative values favor tracing. Maximum drain is in ms, limited to
less than 1,000. The separate RX run verified 41,608 input bytes,
1,300 rejections and four TX checkpoints.

| Boot | Direct | Batch | Combined | Max drain |
| --- | ---: | ---: | ---: | ---: |
| stock-1 | −2.12 / 548.90 | 50.04 / 27.56 | 49.99 / 27.56 | 401.44 |
| ys-1 | −1.30 / 3666.55 | 3.05 / 2.07 | 3.07 / 2.21 | 401.91 |
| ys-2 | 6.92 / 96.88 | −4.53 / −0.44 | −4.53 / −0.73 | 151.03 |
| stock-2 | −1.10 / 7.29 | −2.84 / 3.02 | −3.14 / 3.03 | 407.46 |
| stock-3 | 2.23 / −96.02 | −13.42 / 32.55 | −17.40 / 32.49 | 301.88 |
| ys-3 | 5.81 / −87.91 | −379.32 / 6.95 | −362.78 / 7.01 | 99.06 |
| RX | 14.84 / −2.17 | −4.70 / −49.81 | −6.21 / −49.80 | 352.14 |

The [replay](final.gz) counts four traced calls in ys-1 and two in
ys-2 already past the direct latency threshold by IPC return. With
100 samples, two such calls suffice to miss p99. Removing all
post-return work in those same samples would still miss both latency
checks. In contrast the ys-2 and ys-3 rate checks crossed the limit
after return. This is a sensitivity calculation on the [measurements](measurements.jsonl).
The schedule could change if the writer changes.

The [host suite](host-final.gz), formatting, policy checks, [xtask](rust-final.gz)
and all [53 historical replays](history.gz) passed. The Rust library
suite passed 637 tests and ignored 86. The [new replay](final.gz) also
passed with both SDK variables unset. No full OS gate or hardware run.

## Design and evidence boundary

The [earlier producer](../trace-pair-space/) passed both direct limits
three times. The [earlier child](../../dec24/trace-park/) passed both
batch limits three times. The [combined patch](rx.patch.gz) checks
space for the 19-byte record and 75-byte batch together, keeps two
separate releases and signals once after all decisions. A completed
nonzero generation issues seL4_Yield after signalling its parent.
The [child disassembly](child.asm) shows the loop at 0x400118. Generation
zero retains its withheld memory fault. No extra authority, endpoint,
kernel change or new scheduling reservation. Yield can still consume
CPU if the scheduler selects the child again.

Each QEMU Arm virt boot used a single Cortex-A57 TCG vCPU and the
62.5 MHz guest counter. Both arms ran one direct call and 64 batch
calls per generation, alternating order across 100 generations. Each
traced batch includes the shared wake and drain. The 2 ms per 50 ms
reservations and one-second deadline stayed in force. The shared Linux
host also ran builds and replay checks on separate CPU sets. Guest
counter measurements in this emulator are sensitive to scheduling.
They cannot establish physical cost or a bound on worst-case latency.

## Excluded trials and validation failures

The [initial patch](candidate.patch.gz) emitted an extra child marker
after measurement. The [first six boots](lab/) completed their live
protocol, but the marked candidate is diagnostic only. The ordinary
reader excludes lab markers. Keep the [first sequence](lab-order.txt)
and [measurements](diagnostic.jsonl) separate. Its RX row comes from
the corrected sustained RX run. The first RX run exited 2 because the
child marker was an extra lab record after the isolation checkpoints.
The [replay](../../../../xtask/src/qualification/trace_release.rs) checks
the exact failure against the failed image and verifies in memory that
removing only that line restores checkpoint validation. The second RX
boot and the entire second paired order used the patch without the
marker. The original raw logs remain unchanged. The [first replay](replay.gz)
rejected two hashes in a one-image receipt. The common loader digest
is now [separate](loader.sha256). The [second](new.gz) correctly
excluded the marked candidate from ordinary admission.

The [old reader](before.gz) accepted five conflicting publication,
window and wake records. The [early-wake reader](early-before.gz)
also ignored an indented duplicate. The patched readers identify
damaged records for rejection and require canonical successes.
Replay injects a contradictory signal count alongside the valid count
on every ordinary and RX capture. An [archive sweep](legacy.gz) also
exposed a separate replay regression. The kernel WCET simulator images
carry a root lab override. Ordinary admission correctly rejects them.
The offline diagnostic now verifies its unique scale against the
launcher and kernel configuration, requires ordinary rejection and
checks the underlying reservations separately. The live admission
rules stay unchanged for these images.

## Reproduction

From the checked out PR with Cargo dependencies cached, run

```sh
data=docs/qualification/dec28/trace-yield-space
make GUEST_OS=none qualification-trace-yield-space-replay
make -k GUEST_OS=none BUILD_TMP_DIR="$(mktemp -d)" $(cat "$data/targets.txt")
cargo test --offline -p xtask
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none policy-check
```

For fresh timings use an initialized disposable checkout with the
[recorded SDK and tools](versions) and adjust affinity for the host.
Use the PR revision to include the tightened launcher checks. The
initial live experiment began at the listed base revision. Checks
changed during the first sequence and both sets of logs were replayed
with the final reader. The .rc files record command status and each
.gz log contains combined stdout and stderr.

```sh
set -eu
data=docs/qualification/dec28/trace-yield-space
work=$(mktemp -d)
gzip -dc "$data/rx.patch.gz" > "$work/clean.patch"
for n in stock-1 ys-1 ys-2 stock-2 stock-3 ys-3 rx
do
    case "$n" in
        ys-1|ys-3) git apply "$work/clean.patch" ;;
        stock-2) git apply -R "$work/clean.patch" ;;
    esac
    target=test-trace-paired
    if test "$n" = rx; then target=test-serial-rx-pressure; fi
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" \
        QEMU_TEST_TIMEOUT=300 > "$work/$n.log" 2>&1 || rc=$?
    echo "$rc" > "$work/$n.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img > "$work/$n.sha256"
    gzip "$work/$n.log"
    test "$rc" = 0
done
git apply -R "$work/clean.patch"
git diff --exit-code -- tests/child-spawn
```

For the first sequence replace rx.patch.gz with candidate.patch.gz.
Expect the RX marker conflict and exit 2. The corrected RX run was
acquired before the repeat order and separately from its timing pairs.
The [stock rebuild](restore.gz) between sequences matched the stock
image. The replay checks the original captures by image and launch
status. Fresh timings are independent observations.

The [final stock boot](stock-final.gz) passed the protocol and matched
both the loader and original image digests after removing the trial.
