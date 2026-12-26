# Aligned printable words in the serial collector

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance criteria](criteria.txt) · [Private patch](scan.patch.gz) ·
[Captured boots](paired/) · [Checked measurements](replay.log.gz)

## Collector experiment

Keep the production byte loop. The first experimental launch exceeded
the batch and combined p99 limits. No 30-boot campaign was triggered
by the pilot criteria. The [stock](stock-1.asm.gz) and [experimental](scan-1.asm.gz)
Arm builds use the same STATUS and WRITE service, four-record turns,
configured tags, line lengths, scheduling and loss handling.

The private collector reads a naturally aligned 64-bit word only with
eight bytes inside both the contiguous snapshot and remaining payload
capacity. The Arm load at 0x4011fc and mask test at 0x40121c accept
bytes 32 through 126 for bulk copying. An input high bit rejects the
word. Otherwise adding one to each byte detects DEL, and the lowest
lane below space sets a high bit on subtraction. A rejected word
stays in the private cursor so a newline can end a record or a turn
without rereading any shared byte. Strict alignment still produces
individual destination byte stores at 0x4012b4 and following.

## Host checks

The [new regression](../../../../tests/platform/test_log_serial.c)
passes every byte value through the collector and serial dispatcher at
eight positions and eight wrapped starting offsets. It checks exact
tagged bytes, write counts and cursor completion. Removing only the
[DEL check](unchecked-del.patch) in a disposable candidate caused the
[new output assertion](rejected.log) to abort, exit 134. A separate
[GCC coverage sample](gcov.txt) confirms both fast copies and cached
fallbacks occurred in the full host test. Counts include concurrent
work and are not timing measurements.

| Sanitized build | Stock | Scan |
|---|---|---|
| GCC 15.2 | [Pass](stock-gcc.log.gz) | [Pass](scan-gcc.log.gz) |
| Clang 23.0.0git | [Pass](stock-clang.log.gz) | [Pass](scan-clang.log.gz) |

## Arm virt measurements

Each cell shows median rate loss / p99 increase in percent. Negative
values indicate improvement. The limits are strictly below 5 / 10 in
each scope. Rows follow launch order.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 15.82 / 3.77 | 2.64 / 23.32 | 2.57 / 23.21 |
| scan-1 | -1.07 / -2.95 | 3.58 / 35.08 | 3.33 / 35.35 |
| scan-2 | 0.59 / -91.68 | -50.15 / -0.80 | -20.92 / -0.84 |
| stock-2 | 3.80 / 3411.03 | -2.39 / 24.44 | -0.96 / 24.52 |
| stock-3 | 3.42 / -89.22 | -4.73 / 145.74 | -5.14 / 145.60 |
| scan-3 | 1.77 / 29.16 | 1.28 / 41.78 | 1.27 / 41.64 |

All six boots completed 100 paired generations each. The traced direct
p99 on scan-3 was 158952 ticks in generation 33, with 158847 through
STATUS return and 105 afterwards. Even traced IPC p99 alone exceeded
110% of the full control p99 of 123062. The counter includes time off
CPU. The spread across the stock boots also prevents attributing the
single passing boot to the collector. No physical speedup is inferred.

## Reproduction

Use two disposable build copies in the [Arm lab](../trace-tune/README.md#reproduction).
The lab used the release MCS SDK 2.3.1-agentos-e60776ac-cr2-four-board,
QEMU 10.2.1 TCG, one Cortex-A57 and 2 GiB. The relevant service,
root task, platform include and child spawn sources matched 6e00dce6.
Use the new host test from the evidence checkout in both copies.
Set PROOF to this directory and apply only in the candidate copy with

    gzip -dc "$PROOF/scan.patch.gz" | git apply

In each copy run

    work=$(mktemp -d)
    for compiler in gcc clang; do
        "$compiler" -O2 -g -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include \
          -I platform/include -pthread -fno-strict-aliasing -fsanitize=address,undefined \
          -fno-sanitize-recover=all tests/platform/test_log_serial.c \
          tests/platform/log_serial_driver.c -o "$work/$compiler"
        timeout -k 3 45 "$work/$compiler"
    done

Run each boot in table order in the corresponding copy, preserving
stdout and stderr, status and image hash before the next boot.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    llvm-objdump -d --no-show-raw-insn _build/qemu_virt_aarch64/log_drain.elf

From the evidence checkout with the [SDL build](../cm5-join/README.md#host-regression-with-the-external-display-service) run

    make qualification-trace-scan-replay
    make qualification-trace-joint-replay qualification-trace-edges-replay qualification-trace-pack-replay qualification-trace-blocks-replay qualification-trace-tune-replay qualification-trace-reset-replay qualification-trace-release-replay
    make test-host REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

The [seven earlier replays](prior.log.gz) passed. The new replay pins
the two OS digests to the archived labels. Swapping both complete
triplets including hashes and statuses [failed](swap.log.gz) with
unexpected stock image. PILOT_COSTS counts boots satisfying every
scope. A successful replay includes the original cost failures.
The [host suite](host.log.gz) passed with 545 xtask tests, 18 ignored
and 32 live SDL checks. Some host work overlapped QEMU on the shared
i9-14900KF.
