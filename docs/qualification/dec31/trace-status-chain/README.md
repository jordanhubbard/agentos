# Consecutive STATUS calls through ReplyRecvWithMRs

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [UTC order](order) · [Environment](versions) ·
[Lab commit](base) · [Reader parent](reader)

The [crossed orders](../trace-cross-order/) showed a consistent first-call
penalty. Test whether reducing server work across consecutive calls helps
under the original order. The [earlier register experiment](../../dec24/trace-reply/)
changed the generic exchange. The [repeat experiment](../../dec30/trace-repeat-status/)
cached one reply. This [service patch](trial.patch.gz) leaves the requester
and generic dispatch intact and loops directly on successful STATUS.
The [linked Arm code](service.asm.gz) executes the new syscall at 0x4007a4.

Each iteration checks the IRQ badge before interpreting the returned
message, validates the envelope and checks current slot ownership against
the incoming badge. It reads live baud, RX, TX and error fields, supplies
four registers and overwrites all four remaining words. The first miss
restores the registers to the IPC buffer for ordinary dispatch. Denials
still use the ordinary path. A notification reaches the IRQ path without
a reply. No new authority, sharing, service threads or CPU budget.

## Evidence separation

The [reader](../../../../xtask/src/qualification/trace_release.rs) binds
each role to its own loader and image pair, checks the separate file hash
receipt and replays the ordinary pressure checks. A [corruption](fault.patch.gz)
changes baud only in the new reply path. Require agreement between the
failure marker and the launcher verdict. The RX image separately challenges
stale counts, UART interrupts and recovery. None of these observations
proves all possible transitions between clients.

The failure reader previously admitted a host placement diagnostic
even though the ordinary success reader rejected it. Reproduce with the
first PLACEMENT line from ../trace-host-placement/paired/reverse-1.log.gz
prepended to a decompressed copy of ../../dec30/trace-repeat-status/paired/fault.log.gz.
Recompress that copy and leave the other receipts unchanged. Run
`make GUEST_OS=none qualification-trace-repeat-status-replay SCHED_WORK=DIR`
with DIR containing the modified paired directory. [Before](before.gz)
returned 0. [After](after.gz) returned 2 at the failure check. Both
service replays now exercise this negative case. This excludes mixed
diagnostic receipts without authenticating archives against their owner.

## Results

All six single-vCPU Cortex-A57 QEMU comparison boots passed 100 paired
generations with two direct calls and two batches of 64 per generation.
Only stock-2 passed all six costs. **Reject the candidate.** Direct cost
missed on every trial. The first two trials exceeded the p99 limit
and the last two exceeded the median rate limit. Maximum trial delivery
time was 348.39 ms. These elapsed intervals include scheduling and host
contention. They do not establish why a given tail event occurred.
Keep the [failed 30-boot series](../../dec29/trace-bounded/) in force.

Each cell gives median rate loss / p99 latency increase in percent,
traced versus plain in the same boot. Negative favors tracing. The
strict limits are below 5% and 10% respectively.

| Boot | Direct | Batch | Combined | Max drain ms |
|---|---:|---:|---:|---:|
| trial-1 | 4.36 / 1020.11 | 6.05 / -24.87 | 6.52 / -24.84 | 297.32 |
| stock-1 | -5.61 / -43.81 | 2.18 / 24.77 | 1.95 / 24.44 | 403.23 |
| stock-2 | 4.26 / 1.88 | 1.86 / -45.25 | 0.71 / 0.24 | 98.85 |
| trial-2 | 7.65 / 680.81 | -56.52 / 1.52 | -56.96 / 1.03 | 98.47 |
| trial-3 | 9.19 / -14.99 | -8.42 / 87.86 | -8.35 / 40.88 | 348.39 |
| stock-3 | 8.79 / -38.26 | 6.76 / 1.41 | 5.93 / 1.56 | 541.99 |

[Replay](replay.gz) reports DIRECT_CROSSINGS at STATUS return in
generations 1, 48 and 50 of trial-1 and 7, 35, 66 and 77 of trial-2.
Each already reaches 110% of its boot's plain direct p99. For trial-3,
the traced median through return alone (2,995 ticks) misses the rate
limit against the full plain median (2,832 ticks). Even removing all
subsequent traced work with these samples held fixed leaves each
candidate outside a direct limit. This calculation cannot predict a
different execution schedule. [Screen](screen.gz) returned 2.

The [RX trial](paired/rx.log.gz) verified 41,608 bytes, 1,300 rejections
and four transmit checkpoints. The [fault boot](paired/fault.log.gz)
returned 2 with the expected `FAIL unexpected idle slot status`. The final
[unpatched boot](paired/restored.log.gz) passed with the stock loader
and image hashes. The target patch is archived only. No physical
hardware, production qualification or OS release claim follows.

[Final regression](archivefinal.gz) passed all 71 earlier replay targets
in [regressions](regressions). The [initial run](archive.gz) overlapped
reader edits. [Host tests](host.gz) passed including the xtask library
with 682 passed and 169 ignored. Explicit Make runs above cover the
new ignored archive test.

## Reproduce

Use a disposable clean checkout of the lab commit with the SDK and
vendor revisions in [versions](versions). Set MICROKIT_SDK and SEL4_SDK
to the same SDK root, CARGO_NET_OFFLINE=true and TMPDIR=/var/tmp.
Absolute paths can affect hashes. Set e to the absolute archive path.
Use an isolated checkout without concurrent builds. The host was shared.
Run the following once in [order](order), using v=trial for trial-* and
rx, v=fault for fault and empty v for stock-* and restored. Set target
to test-serial-rx-pressure for rx and test-trace-paired otherwise.

```sh
git diff --exit-code
if test -n "$v"; then gzip -dc "$e/$v.patch.gz" | git apply -; fi
rc=0
timeout -k 10 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$out/$n.log" 2>&1 || rc=$?
if test -n "$v"; then gzip -dc "$e/$v.patch.gz" | git apply -R -; fi
git diff --exit-code
echo "$rc" >"$out/$n.rc"
gzip -nk "$out/$n.log"
sha256sum _build/qemu_virt_aarch64/agentos.img >"$out/$n.sha256"
```

Use n from column one and out pointing to a new paired directory.
Replay on the evidence branch with SCHED_WORK unset, or point SCHED_WORK
at the parent of the new paired directory for the first two commands.
The cost screen is expected to exit 2 on this archive.

```sh
make GUEST_OS=none qualification-trace-status-chain-replay
make GUEST_OS=none qualification-trace-status-chain-screen
taskset -c 24-27 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
taskset -c 24-27 make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
taskset -c 16-19 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```
