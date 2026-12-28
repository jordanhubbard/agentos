# Writing STATUS directly into the serial IPC buffer

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Build](versions.txt) · [Launch order](order.txt)

**Keep the active service unchanged.** The [shared STATUS caller](../trace-call-series/)
missed 23 batch cost checks in 30 boots. This pilot instead changes the
service side of the 64 exchanges. All six paired Arm QEMU boots passed
the protocol. No boot met every cost limit. The [patch](words.patch.gz)
was reverted and did not advance to another 30-boot series.

## Experiment

The [earlier direct path](../../dec25/trace-direct/) constructed a
separate eight-word array. The candidate reuses the current slot
ownership check and a common register writer for generic and STATUS
replies. After header validation it writes the shared baud, RX and
TX counters and flags directly into the service's IPC buffer before
ReplyRecv. It clears unused words on both allowed and denied calls.
It retains the original notification and IRQ handling, endpoint badges,
eight-word transport, requester, collector, pressure and MCS budgets.
The [object text](sizes.txt) grew by 256 bytes. This adds a second
place to maintain the STATUS field layout.

The [GCC](gcc.gz) and [Clang](clang.gz) host suites checked high counter
bits and all eight reply words against expected values for 128 combinations
of owner, slot and open state, plus out-of-range denials. The separate
[RX boot](paired/rx.log.gz) verified 41,608 bytes, 1,300 rejections
and four transmit checkpoints.

## Paired results

Each cell shows median rate loss / p99 increase in percent over the
same boot's plain arm. Strict limits are 5 / 10 in each column.
Negative values indicate improvements. [Replay](replay.gz) checks
100 generations per boot, original authority, pressure, status replies,
ordering, loss, recovery and scheduling. The maximum drain interval
was 37,618,237 ticks at 62.5 MHz (601.89 ms). These are single-vCPU
Cortex-A57 TCG observations on a shared host. They include time spent
descheduled and cannot establish hardware costs or a causal speedup.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 14.74 / 2.08 | 4.45 / 61.62 | 5.46 / 61.48 |
| words-1 | −12.45 / 2.99 | 35.15 / 20.59 | 33.73 / 4.78 |
| words-2 | 3.84 / −2.45 | 4.04 / 2.97 | 18.85 / 21.63 |
| stock-2 | −13.25 / 5.13 | 56.51 / 24.05 | 40.58 / 24.00 |
| stock-3 | 7.55 / −0.10 | 33.60 / 43.82 | 33.41 / 19.33 |
| words-3 | 23.30 / 6448.34 | 1.45 / 1.82 | 1.73 / 2.08 |

## Why passing both components can still miss the target

The [reader](../../../../xtask/src/qualification/trace_release.rs)
now reports the two central observations after summing direct and
batch ticks within each generation. It recomputes their ranks with
direct post-return work removed while keeping batch and IPC durations
fixed. This diagnostic does not change the gate. Replay checks that
the measured ranks and tail crossings reproduce the combined verdict.

In [words-2](paired/words-2.log.gz) the traced median lies between
generation 60 (6,587,256 ticks) and 73 (8,980,305). The plain middle
generations were 65 and 99. Their median was 6,316,883 ticks against
7,783,780.5 traced. Removing direct post-return work still misses the
rate limit. Generations 1 and 7 crossed the combined latency boundary.
At 1 the direct IPC alone added 3,126,767 ticks to a 15,521,544 tick
batch. At 7 the batch alone exceeded that boundary. In
[words-3](paired/words-3.log.gz) direct p99 rose from 45,018 to
2,947,930 ticks. Eleven calls crossed the limit by IPC return.

## Reproduction

Use the [four-board lab](../../runbook.md) and recorded base. Set PROOF
to the absolute path of this directory. Keep one build path. Apply the
patch before words-1 and words-3 and reverse it before stock-2 and after
rx. Run host checks once on the candidate. Run the timed command once per
entry in order.txt, substituting test-serial-rx-pressure for rx. Preserve
both output streams and the Make status before hashing each image.

    gzip -dc "$PROOF/words.patch.gz" | git apply
    for cc in gcc clang
    do
      make test-log-ring-host GUEST_OS=none BUILD_TMP_DIR="$(mktemp -d)" CC="$cc -fsanitize=undefined -fno-sanitize-recover=all"
    done
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    gzip -dc "$PROOF/words.patch.gz" | git apply -R

Run the [new replay](replay.gz), [17 prior pilots](regress.gz) and
[30-boot replay](series.gz) on the revision containing this directory.
The latter reproduced the recorded M3 failure. The [Rust suite](tests.gz)
passed 683 tests with 71 ignored. The [host tests](host.gz) use stock
target sources. Use Bash and the pinned SDL operator for these checks.

    make GUEST_OS=none qualification-trace-status-words-replay
    taskset -c 0-7 make GUEST_OS=none qualification-trace-{short-call,mr-call,compact,call,outline,window,split,short-direct,quick,sporadic-irq,encoded,mid,fixed,duo,joint,blend,release}-replay
    make GUEST_OS=none qualification-trace-call-series-replay
    cargo fmt -p xtask -- --check
    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
