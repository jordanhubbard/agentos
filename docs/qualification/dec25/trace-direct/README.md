# Full-frame serial status under pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Initial sources](source.gz)

## Decision

Keep the normal serial dispatcher. Each of the three Arm QEMU
boots in this pilot completed the required protocol. None met all
the original cost limits. The [separate RX run](rx.log.gz) also
passed, including IRQ bursts, overflow, recovery, private transfer
page, quota and denial checks. All results are on a shared Linux
host. Other builds and test jobs can affect timing.

The [candidate](direct.patch) encodes status directly after the
driver checks the exact eight-word envelope, label, caps and field
length. It checks open slot and owner, constructs all eight reply
words and uses the original ReplyRecv with the original reply cap.
All other operations use generic dispatch. The requester adds a lab
marker after measurement. The guest schedule, clock, pressure,
notification and response contract are unchanged. This introduces
a second encoding path to maintain, particularly if status ever
grows. Changing driver work affects both members of a pair.

Each cell shows median rate loss / p99 increase in percent. The
limits are strictly below 5 / 10 per scope. No instruction observer
was loaded during these three tests.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](paired-1.log.gz)|−25.53 / 4.95|2.63 / 19.19|2.83 / 19.32|
|[2](paired-2.log.gz)|−0.11 / 2127.36|3.89 / 67.24|3.96 / 66.93|
|[3](paired-3.log.gz)|4.22 / −95.91|5.04 / 60.07|3.52 / 59.70|

## Local work versus end-to-end latency

The [observer](count.c) counts guest instructions in a separate
single-vCPU TCG run. The service starts at the return address of
ReplyRecv and ends at the next ReplyRecv SVC inclusive. A block
must match the virtual range and bytes extracted from the linked
serial driver. At the start, the message info and first two words
must indicate the standard status request. At the SVC the reply
label, length and status must match the allowed or denied shape.
A block outside the matched text, including kernel entry, resets
the count. Each complete interval emits the reply code and path
length. CSV rows contain no payload, timing or caller identifier.

This measures only matched paths. It cannot count interrupted
work or prove which tenant issued a call. Code matching is not
a protection-domain identity. Translation block sizes represent
the path under observation and cannot establish physical cycles,
kernel time, or the proportion of misses due to scheduling. The
trusted plugin can affect execution and its boots cannot qualify
latency. The [ordinary reader](../../../../xtask/src/qualification/trace_series.rs)
rejects its launcher marker independently of the guest lab marker.

|Dispatch|Allowed instructions|Denied instructions|
|---|---:|---:|
|[Generic](base.asm.gz)|321|211|
|[Direct](candidate.asm.gz)|70|67|

The [original driver](base.csv.gz) had 12,134 observed allowed
paths and 798 denied paths. The [first candidate](first/candidate.csv.gz)
had 12,194 and 800 respectively. The [initial reader](first/replay.log)
failed because that instrumented candidate was built in a different
checkout and its full image and loader differed from the pilot
images. Both checked driver text sections matched the expected
[hashes](text.sha256). Repeating the candidate measurement in the
original build directory restored both image hashes.

The [matched repeat](candidate.csv.gz) counted 12,188 complete
allowed paths and 800 denials. These counts include status probes
outside the timed pairs. Incomplete paths are excluded. [Replay](replay.log)
checks all three timed boots against the repeat and keeps the earlier
mismatch separate.

[Clang](clang.txt) and [GCC](gcc.txt) each matched 23,040 complete
responses and unchanged client tables under ASan and UBSan. The
permanent register harness now crosses both 32-bit counter rollovers
through normal dispatch, including sticky errors, queued bytes, owner
denial and zero reply tails ([Clang](stall-clang.txt), [GCC](stall-gcc.txt)).
These host tests do not exercise kernel IPC. On the retained sources
[make test-host](host.log.gz) exited zero and [xtask](xtask.log.gz)
passed 535 tests with 10 ignored.

## Reproduction

Use a disposable checkout of 382d1272 with the [paired setup](../../dec24/trace-paired/README.md).
Set PROOF to this directory on the reader revision and work to an
empty absolute scratch directory. Adjust CPU affinity for available cores.

```sh
git apply "$PROOF/direct.patch"
for cc in clang gcc; do
  "$cc" -O2 -std=c11 -Wall -Wextra -Werror -Wno-unused-function \
    -fsanitize=address,undefined -fno-sanitize-recover=all -iquote . \
    -iquote kernel/agentos-root-task/include -Iplatform/include \
    "$PROOF/check.c" -o "$work/check-$cc"
  timeout 25 "$work/check-$cc"
done
for target in test-trace-paired test-trace-paired test-trace-paired test-serial-rx; do
  timeout -k 15 540 taskset -c 4-7 make -j4 "$target" QEMU_TEST_TIMEOUT=300
done
```

For the [pilot host regression](pilot-host.log) copy the reader revision's
tests/platform/test_serial_stall.c into this checkout and run
`make test-log-ring-host`. For counting use the pilot checkout for
candidate and a separate reference checkout with only
`git apply --include=tests/child-spawn/parent_pd.c "$PROOF/direct.patch"`
and a paired build for base. Prepare SCHED_WORK with the
[pinned plugin header](../../dec24/trace-scheduler/README.md).
Run once per checkout with id set to base or candidate. Confirm
[text hashes](text.sha256) before using the corresponding post-ReplyRecv
address. Recheck disassembly if any bytes differ.

```sh
elf=_build/qemu_virt_aarch64/serial_pd.elf
export AOS_TEXT="$work/$id.text" AOS_COUNT="$work/$id.csv"
llvm-objcopy --dump-section .text="$AOS_TEXT" "$elf" "$work/$id.copy"
(cd "$work" && grep "  $id.text$" "$PROOF/text.sha256" | sha256sum -c -) || exit 1
case "$id" in
  base) export AOS_SITE=0x400728 ;;
  candidate) export AOS_SITE=0x400754 ;;
esac
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/count.c"
git apply "$PROOF/launcher.patch"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
timeout -k 15 540 taskset -c 12-15 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
llvm-objcopy --dump-section .text="$work/$id.confirm" "$elf" "$work/$id.copy"
cmp "$AOS_TEXT" "$work/$id.confirm"
```

On the reader revision run the following without lab patches.

```sh
cargo test --locked --offline -p xtask --lib direct_status_frame -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
```
