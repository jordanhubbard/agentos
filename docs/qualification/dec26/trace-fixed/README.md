# Fixed serial tag delimiters under pool pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Private patch](fixed.patch.gz) · [Six boots](paired/)

The collector surrounds a trusted producer name with two constant
six-byte strings. This experiment copies the constants at their known
lengths and scans the variable name only. It keeps the bounded suffix
fallback, producer checks, one WRITE per complete line, wakeup and
acknowledgement rules. The [linked text](builds.txt) grew by 1,710 bytes.
The production collector remains unchanged.

## Acceptance

The [configured collector test](../../../../tests/platform/test_log_serial.c)
runs two adjacent identities of complementary lengths from zero to 31,
with nonzero padding after each NUL. For each of 4,080 ring positions
it checks the exact producer loss notice and both lines, three serial
calls and both acknowledgements. There are 130,560 configurations.
The host fixture uses the actual serial dispatcher with a capture sink.
It cannot demonstrate mapping protection. The root supplies terminated
names in a read-only configuration on the target.

Both the stock ([GCC](stock-gcc.log.gz), [Clang](stock-clang.log.gz))
and candidate ([GCC](fixed-gcc.log.gz), [Clang](fixed-clang.log.gz))
passed ASan and UBSan. A [deliberate truncation](truncate.patch) stops
after 30 name bytes. The previous configured test passed it with
[GCC](gcc-old492.log.gz) and [Clang](clang-old492.log.gz).
The new test rejected it with [GCC](gcc-test_log_serial.log.gz)
and [Clang](clang-test_log_serial.log.gz). No production truncation was
observed. The candidate [QEMU ring recovery test](rings.log.gz) passed.

## Measured results

Each cell gives median rate loss / p99 increase in percent for traced
versus plain operations on the same boot. Negative means improvement.
The last column is the maximum traced drain duration in 62.5 MHz guest
counter ticks. Host scheduling affects this clock. Retain all samples.

| Boot | Direct | Batch | Combined | Max ticks |
|---|---:|---:|---:|---:|
| stock-1 | 4.14 / -1.55 | -0.36 / 24.18 | -0.30 / 7.20 | 24983186 |
| fixed-1 | 16.03 / 1.56 | 5.29 / 47.48 | 5.31 / 47.53 | 28074153 |
| fixed-2 | -6.08 / 1.70 | 1.41 / 47.88 | 1.55 / 46.91 | 28138096 |
| stock-2 | -2.26 / -2.55 | 6.39 / 26.20 | 4.35 / 13.41 | 24882128 |
| stock-3 | 9.59 / 1.81 | 0.77 / 3.28 | 0.43 / 3.25 | 40394582 |
| fixed-3 | 3.35 / 3.04 | 2.99 / 1.30 | 3.27 / 1.23 | 24879976 |

All 600 generations met the one-second deadline. Zero stock and one
candidate boot met every cost threshold. On fixed-1 even removing
all time after traced direct IPC in [sensitivity replay](replay.log.gz)
leaves 13.57% direct rate loss. This calculation does not change the
verdict. Two candidate batch p99 misses also preclude a 30-boot run.

## Reproduction

Use the [lab setup](../../runbook.md), four-board 2.3.1-agentos-e60776ac-cr2
SDK and [recorded compilers](builds.txt). In a disposable tree based on
096360c2 with this test, set PROOF to this directory's absolute path.
Run the following in table order, applying the decompressed fixed.patch for fixed boots
and reversing it for stock. Run test-log-rings once with fixed.patch.
Only the host negative test adds truncate.patch on top of fixed.patch.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-log-rings QEMU_TEST_TIMEOUT=300

Use the [configured sanitizer commands](../trace-idle/#reproduce).
Clang 23 needs -Wno-unused-but-set-global for the old test alone.
Run on restored stock sources with the new host test and replay code.

    make qualification-trace-fixed-replay
    make qualification-trace-idle-replay
    make test-host

[Replay](replay.log.gz) checks exact loader and image hashes, deadlines,
timing and ordered decisions. Replacing fixed-1 and its checksum with
stock-1 was [rejected](swapped.log.gz). The [prior replay](idle.log.gz)
also passed.
The [host suite](host.log.gz) passed including the configured test.
