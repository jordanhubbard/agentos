# Which serial trace stores execute under pressure?

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Source and tools](versions) · [UTC launches](launches) ·
[Captures](paired/) · [Initial controls](early/)

## Scope

The earlier [in-place decision trial](../../dec28/trace-pair-span/)
reserved one contiguous range for both records and released each
independently. This trial changes the direct copy. It keeps the same
STATUS traffic, full 19-byte event, 75-byte line with 64 ordered
decisions, two releases, one wake, one-second deadline, ring capacity,
fallback, active scheduling parameters and collector. The producer
is single-writer. A privileged reader of the mapped page could see
decisions in progress before the second release. No new mapping or
authority is required. The changes to the requester are lab patches.

The [first writer](even.h) uses nine two-byte stores followed by a
single byte on even heads. On odd heads it uses the prior byte writer.
The collector-ready line occupies 25 bytes. Each pair adds 94 and
the modulus is 4,080. Starting at zero, every direct event therefore
starts at an odd address. A disassembly containing halfword stores
does not demonstrate that they executed.

The [second writer](peel.h) handles the odd case by writing one byte
first, then nine aligned pairs. Copies use memcpy to avoid imposing
alignment or type requirements on the source. Both variants keep the
ordinary append path when a complete contiguous pair will not fit.
The independent [probe](probe.patch.gz) checks the ring head and
reservation token on each generation and reports after the stall.
Its timing is excluded from the cost screen.

## Reproduction

Use the [paired setup](../../dec24/trace-paired/#procedures) on Linux.
The image uses one Cortex-A57 vCPU on QEMU Arm virt TCG and a 62.5 MHz
guest clock. Timing includes off-CPU waits and shared-host delays.
Use a dedicated clean checkout at this evidence revision. Keep the
working directory at repository root. Use the SDK recorded in versions.
The initial controls use the header before adding the optional odd
path. Although their requester disassembly matches even-3 exactly, the
image hashes differ. They are checked separately. The last two even
runs in launches replace them for the final control group only.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp SEL4_SDK="$MICROKIT_SDK"
D=$PWD/docs/qualification/dec29/trace-even-span
out=$(mktemp -d)
mkdir "$out/early" "$out/paired"
for p in initial candidate peel probe; do
  gzip -dc "$D/$p.patch.gz" > "$out/$p.patch"
done
for run in stock-1 early/even-1 early/even-2 stock-2 stock-3 even-3 even-rx restore probe peel-1 peel-2 peel-3 peel-rx peel-restore even-1 even-2 final-restore; do
  case "$run" in
    early/even-1) git apply "$out/initial.patch"; git apply "$out/candidate.patch" ;;
    stock-2) git apply -R "$out/candidate.patch"; git apply -R "$out/initial.patch" ;;
    even-3|even-1) git apply "$out/candidate.patch" ;;
    restore|final-restore) git apply -R "$out/candidate.patch" ;;
    probe) git apply "$out/probe.patch" ;;
    peel-1) git apply -R "$out/probe.patch"; git apply "$out/peel.patch" ;;
    peel-restore) git apply -R "$out/peel.patch" ;;
  esac
  case "$run" in early/*) stem="$out/$run" ;; *) stem="$out/paired/$run" ;; esac
  case "$run" in *-rx) target=test-serial-rx-pressure ;; *) target=test-trace-paired ;; esac
  rc=0
  timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$out/run.log" 2>&1 || rc=$?
  echo "$rc" >"$stem.rc"
  gzip -nc "$out/run.log" >"$stem.log.gz"
  sha256sum _build/qemu_virt_aarch64/agentos.img >"$stem.sha256"
  llvm-objdump -d --no-show-raw-insn _build/qemu_virt_aarch64/child_spawn_parent.elf | gzip -nc >"$stem.asm.gz"
done
make GUEST_OS=none qualification-trace-cursor-replay SCHED_WORK="$out"
make GUEST_OS=none qualification-trace-cursor-screen SCHED_WORK="$out"
```

Omit SCHED_WORK for archived replay. Use these independent checks
on the restored source tree.

```sh
make GUEST_OS=none test-trace-even-span CC=clang BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none test-trace-even-span BUILD_TMP_DIR="$(mktemp -d)" \
  CC="gcc -fsanitize=address,undefined -fno-sanitize-recover=all"
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask --lib
make test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Evidence

The [probe](paired/probe.log.gz) confirmed 100 odd heads, with 98
contiguous reservations. Generations 44 and 87 wrapped. The direct
record starts at (25 + 94 × (generation − 1)) mod 4080. The
[reader](../../../../xtask/src/qualification/trace_cursor.rs) checks
the tagged payloads and derives the offsets independently of the
probe. The ordinary measurement reader rejects both the diagnostic
image and the probe marker. The first writer is a byte-copy control
on this workload. The [revised disassembly](paired/peel-1.asm.gz)
has nine halfword stores at 0x402404 through 0x40244c. No instruction
trace was collected during the timed runs.

[Clang](both-clang.gz), [ASan and UBSan](both-san.gz) and
[ThreadSanitizer](both-tsan.gz) passed both implementations. The
[page comparison](../../dec28/trace-pair-space/check.c) now covers
both source parities for each head, free-space and consumer advance
combination. Threaded handoff and the collector snapshot checks use
the same helpers. Reproduce the race check with
`make GUEST_OS=none test-trace-even-span BUILD_TMP_DIR="$(mktemp -d)" CC="gcc -fsanitize=thread -fno-pie -no-pie"`.
[Regression replay](regressions.gz) includes the earlier byte-span and
packed decision checks. [Library tests](library.gz) passed 652 with
114 ignored.

The two sustained RX runs each checked 41,608 bytes, 1,300 rejected
requests and four TX checkpoints. They do not count toward cost.
The timings below are median rate loss / p99 increase in percent
from each ordinary boot. Negative values favor tracing. The limits
are strictly below 5 / 10 in every column. The earlier two controls
are shown separately and excluded from the screen.

| Boot | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| early/even-1 | 36.37 / 1.22 | -40.45 / 21.07 | -74.65 / 21.01 |
| early/even-2 | 0.03 / -3.76 | -0.61 / 73.26 | -0.51 / 73.29 |
| paired/stock-1 | -2.15 / 1224.4 | 49.49 / -0.26 | 49.29 / 23.13 |
| paired/stock-2 | 7.65 / -2 | 1.93 / 22.99 | 1.99 / 22.92 |
| paired/stock-3 | -2.08 / -0.24 | -0.51 / 26.93 | -0.79 / 26.95 |
| paired/even-1 | -0.91 / -7.13 | 11.69 / 25.43 | 11.3 / 25.34 |
| paired/even-2 | 3.27 / -14.97 | 2.76 / 20.67 | 2.42 / 20.65 |
| paired/even-3 | 26.08 / 0.74 | 42.49 / 23.7 | 22.44 / 24.58 |
| paired/peel-1 | 15.27 / -0.67 | 44.61 / 7.84 | 45.93 / 7.89 |
| paired/peel-2 | 0.42 / 2.29 | 3.44 / 19.41 | 3.56 / 20.47 |
| paired/peel-3 | -2.26 / 1.04 | 27.45 / 24.76 | 27.44 / 26.09 |

[Replay](replay.gz) accepted all 17 launches. All three restorations
matched the stock image digest. The [cost screen](screen.gz) failed
with Make status 2. No group passed all limits on any of its three
boots. Retain the stock writer and keep the 30-boot qualification
open. On peel-3 the existing minimum-generations analysis needs at
least 20 changed batches to meet both batch limits even if each can
save up to 50 ms with other observations held fixed. Removing the
two wrap cases alone could not close that gap under this model.
This is a sensitivity bound, not a measurement of scheduler delays.

The [host suite](host.gz) passed. This is experimental QEMU evidence
only. The requester patch was reversed after testing. No release,
physical board, full OS gate or deployment qualification is claimed.
