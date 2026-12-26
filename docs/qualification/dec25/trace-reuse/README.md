# Serial STATUS freshness and consecutive calls

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492).
One Arm virt TCG CPU, QEMU 10.2.1 and SDK 2.3.1-agentos-e60776ac-cr2.
Base 5e65d44f. Only the stronger pressure test and host verification
are integrated. The real driver remains unchanged.

## Missing check

On the base revision, apply freeze.patch.gz using gzip -dc and patch -p1 to return a constant zero
TX count in STATUS while still transmitting all bytes. The pressure
test passed (before.log.gz). It checked IRQ delivery, overflow, recovery
and the response envelope but never demonstrated a fresh TX count.

In the updated image the requester uses its own slot at generations
40, 90, 95 and 99. After verifying RX payload it transmits a numbered
line. Two consecutive STATUS calls must both report the previous
transmit count plus exactly that line's byte length modulo 2^32,
the expected cumulative receive count, sticky error flags, baud and
success. No other client has write rights on this slot. The launcher
requires the four probes in order and the new receipt. This tests
counter progression. It cannot establish honesty of an arbitrary driver
or physical UART delivery. The timed paired profile is unchanged.

The first implementation (first.patch.gz on the base) used the IRQ
completion marker itself as the write. The QEMU host starts the next
burst when it sees that marker. The second checkpoint failed on both
honest and cached boots. An identical unmodified driver image also
passed (repeat). RX can advance before the second snapshot. The new
test sends a separate probe and withholds the triggering marker until
after both observations. No timing sleeps or relaxed counter checks.

Run in disposable checkouts using the configured SDK environment.

    timeout -k 15 540 taskset -c 0,2,4,6 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

|Capture|Result|
|---|---|
|before|Base accepted the frozen counter|
|frozen, frozenfix|First and corrected tests rejected it at the first checkpoint|
|fix1 through fix3|Three matching image digests passed all four checkpoints, 41,608 input bytes and 1,300 malformed requests|
|cachedfix|The disposable reuse driver also passed the corrected test|
|poison, poisonfix|Corruption confined to the reuse branch caused noncanonical reply rejection|

For frozenfix apply freeze.patch.gz using gzip -dc and patch -p1 to this revision. For cachedfix apply
reuse.patch.gz using gzip -dc and patch -p1. For poisonfix additionally apply
poison.patch.gz with gzip -dc and patch -p1. Each negative run returned
Make status 2. Full log streams include the serial output.

## Reusing only the previous reply

For the original timing experiment apply reuse.patch.gz to 5e65d44f.
The PL011 loop may retain the last successful STATUS result through
ReplyRecv. It checks the exact transport and header, original badge,
current owner, open state and slot. An IRQ, invalid request, other
caller or different operation invalidates reuse. The result still goes
through the full eight-word reply codec. This relies on single-threaded
driver state changes. Making client state asynchronous would require
revisiting the invalidation rule. No extra scheduling context or grant.

    timeout -k 15 540 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    timeout -k 15 540 taskset -c 20-23 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
    timeout -k 15 540 taskset -c 20-23 make -j4 test-log-rings QEMU_TEST_TIMEOUT=300

The three pair boots shared a board digest and passed protocol checks.
IRQ pressure and ring recovery passed on the base with the patch.
The two columns of percentages within each cell are median rate loss
and p99 increase. Each must be strictly below 5 / 10. All three failed
direct rate. This shared host comparison cannot isolate cause.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|pair1|13.03 / 306.58|3.18 / -9.03|3.72 / -9.01|
|pair2|10.04 / -10.32|1.02 / -33.19|1.01 / -33.22|
|pair3|9.70 / 14.10|1.26 / -2.15|1.25 / -2.16|

For the host key and parity checks set D to this directory's absolute
path. Run once each with CC=clang and CC=gcc on the patched tree.

    work=$(mktemp -d)
    "$CC" -O2 -std=c11 -Wall -Wextra -Werror -Wno-unused-function -I. -Iplatform/include \
      -iquote kernel/agentos-root-task/include -fsanitize=address,undefined \
      -fno-sanitize-recover=all "$D/check.c" -o "$work/check"
    timeout 30 "$work/check"

Both compilers passed 23,040 key cases including closed and reassigned
slots and compared all bytes in 1,024 repeat replies from the dispatcher.
These host checks cannot exercise IRQ invalidation or seL4 ReplyRecv.

## Regression

The archived IRQ test initially required the new receipt on old logs
(legacy-unit). It now verifies their exact historical receipt and
requires rejection under the current profile. One scratch build lacked
a compressed fixture (missing-fixture). Restoring the existing archived
logs fixed compilation. Unprefixed unit, test-host and gate logs cover
the first probe design. Use final-prefixed evidence for the corrected
design. Source blob IDs are in final-inputs.gz.

    cargo fmt --check -p xtask
    cargo test --locked --offline -p xtask
    taskset -c 1,3,5,7,9,11,13,15 make test-host QEMU_TEST_TIMEOUT=300
    taskset -c 1,3,5,7,9,11,13,15 make gate QEMU_TEST_TIMEOUT=300

The corrected source passed formatting, 559 enabled xtask tests
(15 ignored), test-host and 47 gate checks (27 Arm, 10 x86-64 and
10 RISC-V). Selected two-guest network evidence is in vnet.tar.gz.
The gate does not establish the separate cost limits.
