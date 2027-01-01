# Arm progress sample interval

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Parent](base) · [Build environment](versions)

The [earlier run](../pc-timeout/control/result.json) counted 140 then
1,644 events. It failed the 4,096 minimum. No sleep measurement or
signal record exists for that trial. Its cause remains unknown.

The Linux manager [helper](../../../../tools/management/node.c) ignored
the return from nanosleep. A caught signal can therefore shorten the
requested sample spacing. The production helper installs no user signal
handler. This regression exercises that failure path deliberately.
The new code uses one absolute CLOCK_MONOTONIC deadline, retries EINTR
on that deadline only, then checks the clock again. A timing failure
still allows the normal STOP and final STATUS sequence when exchanges
remain valid. It rejects the claim before writing a receipt. The
10-second alarm, lock handling, six exchanges, minimum progress and
state checks are unchanged. Rebuild the arm-runtime manager image.
The seL4 target and claim format are unchanged.

With AOS_PROGRESS_TIMING=1 the submitting helper emits the measured
interval in ns to stderr after successful verification. It is excluded
from the claim and from inspection. The interval covers the manager
wait, excluding its two STATUS exchanges. Invalid progress diagnostics
include the interval even without the flag. The discarded-reply test
also samples the Arm target QEMU vCPU's Linux schedstat before and
after SSH. These samples include unrelated work during SSH connection
and teardown. No conversion to seL4 scheduling budget is justified.
Missing thread data yields null, never an assumed zero.

## Reproduction

Use the pinned [PC admission disk](../pc-admission/) and the
[installed-pair environment](../pc-timeout/#reproduction). Only
disposable regular files are used. Affinity sets describe this host.
Live trials overlapped. Run with fresh private output paths.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
out=$(mktemp -d)
make GUEST_OS=none test-management-node CC=gcc
make GUEST_OS=none test-management-node CC='clang -fsanitize=address,undefined -fno-sanitize-recover=all'
MGMT_RESULT="$out/installed" taskset -c 8-15 make GUEST_OS=none qualification-management-pc-reconcile
MGMT_RESULT="$out/ordinary" taskset -c 0-7 make GUEST_OS=none qualification-management-pc
MGMT_RESULT="$out/slow" taskset -c 16-23 make GUEST_OS=none qualification-management-pc-reconcile
make GUEST_OS=none qualification-management-pc-replay
cargo test --locked --offline -p xtask --test management
taskset -c 24-31 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$out/build"
```

## Results

In a disposable checkout of the parent revision, apply the decompressed
[regression patch](interrupt.patch.gz) with git apply and run
test-management-node. The first test draft failed compilation on an
unused test wrapper (initial). The corrected draft on the original
helper aborted at 100,094,213 ns between the simulated peer sending
reply 3 and receiving request 4 (before). Its temporary directory
remained after Make cleanup. I removed the empty claim and directory. With the helper change the same test took
500,210,927 ns (after). The final test checks an actual EINTR, the
unchanged deadline, a real caught signal, premature success from
the injected clock and a hard clock error. GCC measured 500,081,438 ns
and Clang with ASan and UBSan measured 500,084,356 ns. Both passed.
These socket tests use synthetic peer responses. They verify helper
behavior only. The host regression passed 716 focused tests, 195 ignored.

### Installed targets

The installed and ordinary pairs passed including the Arm restart,
the original PC job, role checks and disk digests. The first run used
a discarded reply. The manager recorded 500,081,850 ns for its wait
and the first worker went from 41 to 8,783. Ordinary used the default
dispatcher, with no timing flag, and went from 873 to 11,134.

The concurrent [slow trial](slow/result.json) on CPUs 16–23 failed
at the PC SSH deadline (8,043,616 µs) before any Arm placement.
The first console snapshot ended after the initial pressure line.
Inspection on another SSH session already found a retired job by
8,795,101 µs. The second snapshot included the terminal marker.
The first replay (first.gz) rejected the different snapshots. The
failed-case reader now requires the first 10,592 bytes to be a strict
prefix of the completed 10,973-byte capture, before the survivor
result. Both receipts must still match, including the challenge.
The previous equal-snapshot reader must reject this case. Its rules
remain in force for earlier tests (fixed.gz). This is no credit for
a timely reply or Arm progress.

In the initial installed run QEMU's threads shared the process name.
Both scheduler samples are null. A separate launch with
`-name debug-threads=on` exposed [CPU 0/TCG](named.txt). Subsequent
Arm management test launches enable this QEMU naming option. For
these additional discarded-reply trials use the same command as
installed with fresh output paths named named, named0 and named16
and CPU sets 8–15, 0–7 and 16–23 respectively. The test does not
choose a busy thread heuristically. The archive reader checks the
named trial's PID, thread identity and monotonic counters, the
manager boot ID, request ID, status and sample minimum.

| Trial | Arm before → after | Manager wait ms | SSH bracket ms | vCPU runtime ms | vCPU runnable wait ms | Full test |
|---|---:|---:|---:|---:|---:|---|
| [named](named/arm-interval.json) | 424 → 10248 | 500.166 | 844.307 | 215.699 | 0.879 | pass |
| [named0](named0/arm-interval.json) | 658 → 8534 | 500.138 | 837.410 | 217.172 | 7.972 | pass |
| [named16](named16/arm-interval.json) | 134 → 3970 | 500.067 | 976.050 | 234.889 | 13.509 | fail |

The [named16 failure](named16/result.json) matters. It reproduced
insufficient Arm progress despite the full monotonic wait. The helper
correctly refused success 126 events below the minimum. Interrupted
sleep cannot explain this particular miss. The host CPU samples cover
the whole submit operation, including virtual idle activity. They
cannot identify worker time, contention or the cause of the shortfall.
The progress reliability issue remains open. The failed trials are
excluded from success counts. The [replay](replay.gz) preserves both
failures and verifies four successful pairs. [Management tests](full.gz)
passed 13 with 11 opt-in tests skipped. The final host rerun repeated
716 focused passes and 195 ignored. No seL4 runtime change, OS gate,
physical platform test or qualification credit for the earlier failures.
