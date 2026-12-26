# Retained serial data under pressure and 19-byte publication

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Stall criteria](fault-criteria.txt) · [Copy criteria](criteria.txt)

## Stall regression

The Arm requester fills the 4080-byte SPSC data area to its usable
capacity with 4078 dots and a newline. The next 32 writes must fail.
STATUS must still succeed while the collector is stalled. After a
signal the collector reports the count, sends the retained bytes in
15 lines of 255 dots and one of 253, then delivers a recovery line.
The host used to check only the count and recovery around this payload.
A private requester changed byte 2040 to an exclamation mark. This
tests transcript integrity. It does not induce actual corruption in
the collector or establish resistance to a dishonest producer.

The host now checks the retained lines in order and rejects unexpected
attributed records. Counts and payload remain producer assertions.
The mutation regression failed on the original reader (before.log.gz).
The intermediate suite (after.log.gz) flagged an older experiment
that emits an extra cursor-timeout line after recovery. Its archived
test now verifies this specific event separately, checks rejection by
the ordinary reader, then removes only that event for timing replay.

## Copy experiment

On d948cb7d the paired workload publishes 19 bytes followed by 75
bytes. A full pair preserves head parity. The disposable half.patch.gz
uses nine aligned halfword stores and a final byte for an empty ring,
aligned source, even head and sufficient contiguous room. The same
release store commits the record. Other cases use the existing append.
The disassembly of the candidate requester (half.asm.gz) contains
the STRH sequence at 0x2204 through 0x2244. This says nothing about
how often that path ran. No guest change is adopted.

Clang and GCC each passed 179526 complete page comparisons against
the ordinary append including return value, loss wrap, all head
positions, both source parities, 22 capacity gaps and bad cursors.
Run from a disposable tree with the candidate applied and P set to
this evidence directory.

```sh
for cc in clang gcc; do
    "$cc" -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=address,undefined \
       -fno-sanitize-recover=all -I platform/include "$P/bounds.c" -o _build/bounds
    _build/bounds
done
```

## Results

All six ordinary Arm boots completed 100 generations. No candidate
or reference boot met every cost target. Only half-2 passed the direct
comparison. Keep the original writer and all qualification limits.
Each row gives direct, batch, combined. Each triple gives signed median
rate loss and p99 latency increase in percent, then whether both were
strictly below 5% and 10% respectively. A negative value is better.

```text
base-1 [6.76,-94.31,false] [2.87,33.25,false] [1.24,32.18,false]
base-2 [9.24,-1.11,false] [83.99,44.55,false] [83.56,-0.65,false]
base-3 [31.54,14.73,false] [47.53,2.58,false] [46.99,2.18,false]
half-1 [7.31,5.82,false] [46.37,23.99,false] [43.76,24.12,false]
half-2 [-2.21,-0.22,true] [-2.3,27.37,false] [-2.02,27.36,false]
half-3 [5.7,-82.49,false] [21.1,1.13,false] [6.67,1.15,false]
```

Guest ticks at 62.5 MHz, plain then traced. Each triple gives post-IPC
median, post-IPC p99 and IPC p99. The post interval includes validation
and may include scheduling delay. Even the lower two candidate medians
for traced post-return work exceeded both of the lower two reference
values. The samples do not establish a throughput improvement.

```text
base-1 [[39.0,1699,2518401],[138.5,67807,143218]]
base-2 [[35.5,694,219139],[137.0,32944,26329]]
base-3 [[51.0,8557,2557591],[209.5,37127,2513964]]
half-1 [[80.0,497,2952461],[337.0,2913641,2887128]]
half-2 [[36.0,5003,2695981],[168.5,30146,112138]]
half-3 [[36.5,191,199085],[155.5,6255,34653]]
```

## Reproduction and scope

QEMU 10.2.1 TCG Arm virt, one Cortex-A57, SDK 2.3.1-agentos-e60776ac-cr2,
shared i9-14900KF Linux host. Concurrent tests can affect timings.
Use separate disposable copies, applying patches individually with
gzip -dc "$P/NAME.patch.gz" | patch -p1. Base and half use d948cb7d
without and with half.patch.gz respectively. Run half-1, base-1,
base-2, half-2, half-3, base-3 with the first command. The fault
injection is independent. Run the second command on d948cb7d with
fault.patch.gz (fault), then on the corrected host with the same guest
patch (detected), then on the corrected host without patches (clean).

```sh
timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
timeout -k 15 550 taskset -c 16-19 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

The same loader and faulty board image passed the old checker (exit 0)
and failed the updated checker at producer record 211 (exit 2). Replay
of the first transcript now fails there too. On this revision run
cargo test --offline --locked -p xtask and make test-host.
Replaying [the archived 30 boots](../trace-intervals/series) with
make qualification-trace-paired and AOS_TRACE_REPLAY pointing at the
decompressed logs and matching .rc files still fails. The [compared
reports](regression.txt) agree. No new 30-boot claim.

The separate clean recovery check passed all six limits in one boot
(direct 4.04 / 4.74%, batch 0.92 / 1.38%, combined 1.63 / 3.01%).
Host results were 569 passed, 15 ignored across unfiltered xtask test
binaries, and make test-host passed. The full OS gate was not rerun
for this host-only change.
