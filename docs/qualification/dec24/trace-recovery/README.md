# Retained serial output under saturation

For [#492](https://github.com/jordanhubbard/agentos/issues/492), preserve
the complete lines surviving overflow while changing publication cost.
The previous readiness check on 318c29b1 could pass without any of the
15 long lines. The baseline boot passed with all 15 present.

In [the operator probe](../../../../platform/operator-session/operator_pd.c)
the two short lines and a 4080-byte append compete for at most 4079 bytes.
Even if neither short line has drained, the retained part of that append
contains 15 full 255-byte lines plus a partial line. Check the raw serial
file after QEMU exits. Require both short lines in order, all 15 tagged
lines, and the clean final line with no surviving suffix. The repeated
lines have identical contents, so equal-count substitutions between them
are indistinguishable. This tests formatting and routing, not cryptographic
provenance.

The first validator incorrectly required the loss notice immediately
after both short lines. The normal and first isolation boots placed it
after one and zero respectively. See initial/ for both failures and the
correction diff. [The drain](../../../../services/log-drain/log_drain.c)
samples the counter before the head. Require exactly one notice at a
possible scan boundary before the clean line. No notice can split the
15 lines published under one head update. Operational markers still
check TX failure and recovery and denied legacy registration.
The Rust test replays a previous UART capture and checks mutations.

## Reproduction

Use the sdk-v080 environment (Microkit 2.3.1-agentos-e60776ac-cr2), Rust 1.98.0 and QEMU 10.2.1,
qemu_virt_aarch64 without a guest OS. Run from the checkout root.

```sh
cargo test --locked --offline -p xtask --lib log_recovery -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
for target in test-log-rings test-log-isolation test-log-collector-fault
do
    timeout -k 20 780 taskset -c 4-7 make "$target" QEMU_TEST_TIMEOUT=180 QEMU_TEST_SSH_PORT=12943
done
```

CPU masks are local to the test host. base.gz and host.gz contain source
object manifests. Each Make scenario records the exit status, compressed
log and image hash. Mode 4 exercises collector failure separately and
does not apply the recovery sequence check.

## Interleaving defect

The corrected validator exposed a real failure in
interleaved/test-log-isolation.log.gz. During the seventh operator
payload record (counting the two short lines), a command-console
FEAT_OK diagnostic appeared between bytes 256 and 257 of a tagged
284-byte write. The remaining 27 characters and newline lost their
attribution. The original marker check would have missed it.

The [serial contract](../../../../kernel/agentos-root-task/include/contracts/serial_limits.h)
allows 319 bytes for the single nonzero collector badge configured by
map_serial_driver. The collector formats into 320 bytes including NUL.
Other clients, including badge zero, retain 256 bytes. The mux still
checks slot ownership, selects the badge's transfer page, and uses the
same FIFO wait budget. Its maximum collector service per request
increases by 63 bytes. This does not serialize external debug output or
guarantee a complete write on hardware failure. Upgrade the mux and
collector together. A new collector with an older driver could see short
receipts. Roll back the whole image.

The host bridge exercises the configured collector badge, verifies exact
bytes and one write per line across 65,025 length pairs, and checks the
slot boundaries. The stall suite checks the ordinary and collector caps.
To repeat the sanitizer check from the checkout root run

```sh
gcc -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include -I platform/include -pthread -fno-strict-aliasing -fsanitize=address,undefined tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o _build/tmp/logtest
timeout 45 _build/tmp/logtest
```

## Result

After the fix, make test-host and the sanitizer run passed. The xtask
suite passed 528 tests with ten ignored. The single normal boot and
three isolation boots passed the same strict validator that caught
the split. The separate mode 4 collector crash check passed with 32
drops. All are local QEMU or host observations. No trace cost campaign
was run on this change. Keep #492 open.

The broader regression command also passed (gate.rc and gate.log.gz).

    timeout -k 20 1500 taskset -c 4-11 make gate QEMU_TEST_TIMEOUT=180 QEMU_TEST_SSH_PORT=12943
