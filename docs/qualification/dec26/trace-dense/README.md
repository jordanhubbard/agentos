# Serial metadata locality under paired trace pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Test-only driver](dense.patch.gz) ·
[Host fixture adaptation](adapt.patch.gz) · [Paired logs](paired/)

## Hypothesis

STATUS checks ownership and reads counters on the same serial service
that accepts trace writes. Each slot also stores a receive queue that
STATUS never accesses. The experiment separates the eight queues and
reorders the remaining fields. It preserves the baud, counters, widths,
owner checks, permissions, queue capacity, scheduling and message path.
Each successful OPEN clears its queue as well as the metadata.

In the [original Arm binary](stock.txt) clients occupied 4,480 bytes.
In the [experiment](dense.txt) metadata occupied 256 bytes and queues
4,160 bytes. The table stride fell from 560 to 32 bytes. ELF text fell
by 24 bytes and reported BSS stayed at 7,176 bytes. These numbers say
nothing about cache misses on physical Arm hardware.

## Unread data across a change of owner

The [host regression](../../../../tests/platform/test_serial_stall.c)
uses the serial dispatcher, receive fan-out and per-caller transfer pages
with a test register page. Queue 1 through 512 bytes carrying parity
errors, close without reading, and give the slot to a new badge. Check
denials for the previous owner, reset STATUS, an empty read, every byte
of the destination page and the exact prefix retained by a second reader
that stays open throughout. The last iteration overflows a 511-byte queue.

| ASan and UBSan | GCC | Clang |
|---|---|---|
| Original driver | [Pass](stock-gcc.log.gz) | [Pass](stock-clang.log.gz) |
| Separate queues | [Pass](dense-gcc.log.gz) | [Pass](dense-clang.log.gz) |
| Omit queue reset, previous test | [Missed](old-gcc.log.gz) | [Missed](old-clang.log.gz) |
| Omit queue reset, new test | [Caught](fault-gcc.log.gz) | [Caught](fault-clang.log.gz) |

The injected omission exposed one pending byte to the replacement
reader. The production driver clears the entire slot on OPEN.

## Reproduction

Use the [lab setup](../../runbook.md) with Clang 21.1.8, the four-board
Microkit 2.3.1-agentos-e60776ac-cr2 SDK and QEMU 10.2.1 TCG on Arm virt
with one Cortex-A57. Use a disposable checkout and set PROOF to this
directory's absolute path. For the driver trial apply the first patch.
The second patch updates host tests that inspect private queue fields.
Reverse both for stock. Run each paired boot in table order below in
the same build directory. Run RX with the experimental driver.

    gzip -dc "$PROOF/dense.patch.gz" | git apply
    gzip -dc "$PROOF/adapt.patch.gz" | git apply
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

For the negative control remove just the new receive_queues[slot]
assignment in handle_open. For the previous test use test_serial_stall.c
from f9b3eaeb with only the two direct queue references updated.
Repeat with both compilers and capture exits including assertion failures.

    work=$(mktemp -d)
    for cc in gcc clang; do
        "$cc" -std=c11 -Wall -Wextra -Werror -Wno-unused-function -O2 -g \
          -iquote kernel/agentos-root-task/include -fsanitize=address,undefined \
          -fno-sanitize-recover=all tests/platform/test_serial_stall.c -o "$work/$cc"
        timeout -k 3 15 "$work/$cc"
    done

## Results

Each cell gives median rate loss / p99 latency increase in percent.
Require strictly below 5 / 10 for each scope. The last column gives the
longest traced direct start to drain in 62.5 MHz guest ticks. This clock
includes descheduling on the shared host. Host tests ran concurrently.

| Boot | Direct | Batch | Combined | Maximum drain |
|---|---:|---:|---:|---:|
| stock-1 | -3.44 / 0.48 | 1.88 / -19.12 | 1.71 / -19.06 | 34608988 |
| dense-1 | 2.21 / 4.74 | -0.14 / 1.26 | -0.22 / 1.40 | 25000641 |
| dense-2 | -5.27 / -98.62 | -4.25 / 22.78 | -4.42 / 22.75 | 25109065 |
| stock-2 | 4.20 / 7908.14 | 7.99 / 5.08 | 8.37 / 5.07 | 24905340 |
| stock-3 | -1.34 / -41.74 | 40.56 / 4.00 | 7.96 / 3.95 | 6134590 |
| dense-3 | 10.56 / -0.54 | 25.94 / 23.88 | 25.86 / 23.86 | 18844479 |

The [six launches](paired/) completed 600 generations. Each build
passed all costs once in three launches. Dense-2 missed batch and
combined p99. Dense-3 missed all median limits and both longer p99
limits. Keep the ordinary driver. No 30-boot campaign or aggregate
cost claim follows from this experiment.

Run `make qualification-trace-dense-replay` on the evidence checkout.
The [replay](replay.log.gz) checks launch identities, protocol and timing
consistency independently of the performance verdict. Substituting the
stock-1 log and checksum for dense-1 in a copy of paired/ [failed](swap.log.gz)
with SCHED_WORK set to the parent of that copy. The [host suite](host.log.gz)
and replays for [merged](merged-replay.log.gz), [exact](exact-replay.log.gz),
[tags](tags-replay.log.gz) and [scan](scan-replay.log.gz) passed.

The separate [Arm RX pressure run](rx.log.gz) verified 41,608 bytes,
1,300 rejections and four transmit checkpoints on the experimental driver.
The committed changes affect tests, replay and evidence only.
