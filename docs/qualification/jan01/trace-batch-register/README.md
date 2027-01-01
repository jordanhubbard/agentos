# Compact batch STATUS on Arm virt

**Do not promote.** Neither five nor regbatch passed all six cost checks
in any of three timed boots. The [criteria](criteria.txt) require all
three before considering 30. This is a private QEMU experiment for
[#492](https://github.com/jordanhubbard/agentos/issues/492).
The shipping protocol, authority and performance limits are unchanged.

## What changed

[Five](../trace-frame-five/) uses 200/5000 microseconds each for
requester and serial, 2000/50000 for the collector. The [delta](delta.patch.gz)
retains the direct exchange, both arms, grouped output, all 100 child
lifetimes and 64 synchronous batch requests per arm per generation
(60 owned, four denied). Only batch STATUS uses the new label.
One register carries the slot. Four reply registers carry length and
20 payload bytes with zero padding. Both sides use the register IPC
interface. This establishes no kernel fast path. The service checks
the current badge and slot every time. The requester reconstructs
the logical frame and checks the reply including unused bits.
The collector ELF hashes differ, but both stripped ELFs and the two
flat binaries [matched](collector.sha256) using llvm-objcopy with
--strip-debug and -O binary respectively.

## Protocol and recovery

* [First attempt](initial/) failed after measurements. Reporting had
  already emitted TX bytes. The corrected post-report probe requires
  nonzero TX and byte parity with full STATUS for both owned and denied
  requests. The idle checks during timed work remain. All three
  candidate boots also rejected ten malformed requests each (lengths
  0 through 9, high slot bits for length 1).
* [Original order](refused/order) ended with a real RX refusal. The
  additional lab line was an unexpected isolation event. Replay verifies
  that exact failure and diagnoses it by removing only the one receipt
  in memory. The [separate retry](retry-order) changed the prefix from
  lab to probe in the RX requester and its launcher check. The unchanged
  isolation checker accepted the fresh boot including overflow and
  recovery. No timed samples were replaced.
* [Fault](fault/) sets bit 32 of the last reply word in the serial
  service. The same timed requester rejected the shape. The failed
  boot exits 2. The fault target requires that refusal and a fresh
  stock pass. Both stock restorations are checked independently.
  The first retry target invocation failed before launch due to its
  base path (rx.gz). The corrected invocation is retry.gz.

## Reproduce

From the repository root with the Rust toolchain and historical git
objects including [base](base), run:

    make GUEST_OS=none qualification-trace-batch-register-replay
    make GUEST_OS=none qualification-trace-batch-register-screen

Expect successful evidence replay and a failed cost screen. For live
runs use a clean dedicated TRACE_FRAME_LAB checkout at base with the
[recorded SDK and tools](versions), CPUs 8,10,12,14 and fresh absolute
output directories. The live target now uses the corrected RX marker.
The RX-only target repeats that part and stock, without new timed trials.

    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-batch-register-live SCHED_WORK="$work/full"
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-batch-register-fault SCHED_WORK="$work/fault"
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-batch-register-rx-live SCHED_WORK="$work/rx"

## Measurements

Pairs give median rate loss and p99 latency increase in percent.
Negative values indicate improvement. The two absolute batch columns
are median ticks at 62.5 MHz. See [all costs](costs.jsonl).

| Boot | Plain batch | Traced batch | Direct | Batch | Combined | Peak drain ms |
|---|---:|---:|---:|---:|---:|---:|
| regbatch-1 |2523797|2831351|1.24 / 91.44|10.86 / 6.41|8.36 / 7.29|276.30|
| five-1 |2398167.5|2825431|1.06 / 192.46|15.12 / -9.25|14.84 / -9.25|656.60|
| five-2 |2215280|2803968|1.41 / -64.21|20.99 / 19.37|20.17 / 19.38|660.42|
| regbatch-2 |2245295.5|2803804.5|5.72 / -35.76|19.92 / 31.90|11.22 / 29.73|669.39|
| regbatch-3 |2519548.5|3138446.5|11.43 / -6.21|19.72 / -8.43|20.13 / -7.27|490.31|
| five-3 |2413189.5|2796005|1.27 / -0.38|13.69 / 28.49|10.82 / 27.99|691.24|

All six stayed below the drain deadline. The smallest batch loss
(regbatch-1) coincided with a slower plain median than any control.
There is no consistent reduction in absolute traced batch time.
These are elapsed intervals on one emulator host. They cannot isolate
copy cost from scheduling and host delay.

The first reader attempt (replay.gz) hit the normal exclusion of lab
transports. The [private reader](../../../../xtask/src/qualification/trace_batch_register.rs)
requires that exclusion before removing exactly one verified parity
line for scoring. It checks the original timings and launcher metrics.
[Replay](replay2.gz) passes, [screen](screen.gz) refuses costs, and
[duplicate](duplicate.gz) refuses regbatch-1 copied over regbatch-2.
The host suite and previous requester and serial replays passed.
No system-wide gate or physical qualification is claimed.
