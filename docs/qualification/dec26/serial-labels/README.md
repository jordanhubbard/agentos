# PL011 virtual port labels

[Issue 518](https://github.com/jordanhubbard/agentos/issues/518) ·
[Driver](../../../../services/serial-mux/serial_pd.c) ·
[Host test](../../../../tests/platform/test_log_serial.c) ·
[Arm test](../../../../services/log-drain/log_drain.c) ·
[Verifier](../../../../xtask/src/log_recovery.rs)

## Observed behavior

The old banner left an extra zero after single-digit identifiers.
For larger numbers it skipped the first four prefix characters and
retained only the last two digits. With the same new tests the old driver
from 7975cd45 failed the [host check](before-host.log) at port 1 and
the [live verifier](before.log.gz) on [Arm](before.serial.gz). Both
10 and 110 emitted `t10]`. This made diagnostic output ambiguous.

The corrected driver formats at most ten digits. Raw port zero still
omits the banner. The original remaining-poll counter spans every banner
and payload byte. WRITE and STATUS count only accepted payload bytes.
A caller chooses the number and may write arbitrary bytes. The label
cannot identify a principal or authorize an operation.

## Validation

[GCC](stock-gcc.log.gz) and [Clang](stock-clang.log.gz) with address and
undefined behavior sanitizers exercised the dispatcher, a captured byte
sink and the same slot through 65,537 open, write, status and close
cycles. The [host suite](host.log.gz) passed with 546 xtask tests, 19
ignored and 32 live SDL checks. This build included the separate paired
trace replay test, ignored in the default run.

The [Arm log-ring run](test-log-rings.log.gz) used real IPC, driver,
PL011 emulation and [serial capture](test-log-rings-1.serial.gz).
The disposable collector opens each virtual port, submits the same
payload, closes the slot, then resumes ordinary raw logging. The verifier
requires exactly seven labels in order and raw startup. The same
checks passed in [fairness](test-log-fairness.log.gz) and all three
[isolation probes](test-log-isolation.log.gz). The separate
[collector-fault scenario](test-log-collector-fault.log.gz) also passed.
It has no port probe. No physical UART was exercised.

Use QEMU 10.2.1 Arm virt, the release MCS SDK
2.3.1-agentos-e60776ac-cr2-four-board and the [SDL setup](../cm5-join/).
Run each target separately.

    make test-host REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"
    for t in test-log-rings test-log-fairness test-log-isolation test-log-collector-fault; do
        make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done
    for cc in gcc clang; do
        out=$(mktemp -d)
        "$cc" -O2 -g -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include \
            -I platform/include -pthread -fno-strict-aliasing -fsanitize=address,undefined \
            -fno-sanitize-recover=all tests/platform/test_log_serial.c \
            tests/platform/log_serial_driver.c -o "$out/check"
        timeout -k 3 45 "$out/check" || exit 1
    done
