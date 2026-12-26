# Checking idle producers after a coalesced wake

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Collector experiment](idle.patch) ·
[Six paired captures](paired/)

A single wake can require checking every active producer. Even an empty
ring went through drain_turn, looked up the producer and release-stored
the unchanged tail. The private experiment skips that turn after
begin_drain processes the loss counter and validates both cursors.
A producer arriving after the snapshot still needs its own wake.
Publication, acknowledgement of nonempty snapshots, scheduling,
service authority and the one second deadline are unchanged.
The [stock](stock.txt) and [experimental](idle.txt) Arm collector
binaries differ by eight bytes of text. This does not measure saved
cycles or establish any physical CPU benefit.

## Regression coverage

The legacy host test exercises registration by IPC. The added
[configured test](../../../../tests/platform/test_log_serial.c)
builds the real collector's AGENTOS_LOG_RINGS branch, gives it a local
identity table and uses the serial dispatcher with captured UART output.
It checks that registration and status are refused, that an empty scan
preserves fragments, and that loss clears only the reporting producer's
fragment. It also checks counter wrap, a malformed cursor and recovery.
This host test does not enforce capability rights or mapping protections.

| Collector | GCC ASan and UBSan | Clang ASan and UBSan |
|---|---|---|
| Stock | [Pass](orig-gcc.log.gz) | [Pass](orig-clang.log.gz) |
| Skip empty turn | [Pass](idle-gcc.log.gz) | [Pass](idle-clang.log.gz) |
| [Suppress loss on empty](fault.patch) | [Caught](fail-gcc.log.gz) | [Caught](fail-clang.log.gz) |

## Reproduce

Use the [lab setup](../../runbook.md), Clang 21, QEMU 10.2.1, Arm virt
Cortex-A57 TCG with one vCPU and the four-board Microkit 2.3.1
agentOS e60776ac CR2 SDK. In a disposable checkout set PROOF to the
absolute path of this directory. Apply idle.patch for experimental
boots and reverse it for stock. Apply fault.patch on top of idle.patch
only for the negative host test. Use available CPUs on the host.

    make test-log-ring-host GUEST_OS=none
    make test-host
    work=$(mktemp -d)
    for cc in gcc clang; do
        "$cc" -std=c11 -Wall -Wextra -Werror -Wno-unused-function -fno-strict-aliasing \
            -DAGENTOS_TEST_HOST -DTEST_CONFIGURED_RINGS -iquote kernel/agentos-root-task/include \
            -I platform/include -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
            tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o "$work/$cc"
        timeout 15 "$work/$cc"
    done
    git apply "$PROOF/idle.patch"
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-log-rings QEMU_TEST_TIMEOUT=300
    make qualification-trace-idle-replay

## Results

[Replay](replay.log.gz) verified the loader and image pins and 100
generations in each capture. Replacing all three experimental logs and
matching image receipts with the [dense trial](../trace-dense/) was
[rejected](foreign.log.gz). Each cell gives median rate loss / p99
increase in percent. Negative values indicate improvements. Maximum
drain spans direct request start through traced batch drain in 62.5 MHz
guest ticks. Shared host descheduling is visible in this clock.
Host tests overlapped the series.

| Boot | Direct | Batch | Combined | Maximum drain |
|---|---:|---:|---:|---:|
| stock-1 | 11.72 / 0.14 | 48.06 / 25.17 | 48.01 / 2.14 | 25063698 |
| idle-1 | 8.13 / -99.04 | 1.69 / 35.40 | 1.92 / 35.33 | 21903963 |
| idle-2 | 3.45 / -1.31 | 82.05 / 87.53 | 81.81 / 3.55 | 9251762 |
| stock-2 | 2.89 / 15.14 | 0.67 / 2.82 | 1.09 / 28.61 | 24974497 |
| stock-3 | 2.04 / 6847.03 | -3.85 / 0.47 | 1.00 / 1.31 | 8669228 |
| idle-3 | 1.42 / 0.65 | 1.18 / 21.09 | 1.13 / 21.06 | 21808089 |

Neither group passed all six limits on any boot. Batch p99 missed on
every experimental run. In idle-2 the plain median was 492,084.5 ticks
and traced median was 2,742,062.5 ticks. All 600 generations met the
deadline. The worst observed drain took about 401 ms. Keep the production
collector unchanged. This series does not qualify a 30-boot campaign.

The experimental [QEMU ring test](rings.log.gz) passed, including legacy
denials, producer loss and recovery. [Fast host tests](fast.log.gz),
[full host tests](host-final.log.gz) and earlier [dense](dense-recheck.log.gz)
and [merged](merged-recheck.log.gz) replays passed. The full host run
included 548 xtask passes and 25 ignored tests. No hardware claim follows.
