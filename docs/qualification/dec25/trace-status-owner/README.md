# Dispatch STATUS with the authorized serial slot

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Selection criteria](criteria.txt) · [Campaign criteria](series.txt)

The [serial service](../../../../services/serial-mux/serial_pd.c) used to
validate the opcode and length, decode the slot, check the bound badge
and open state, search the registered handlers, then decode and check
the slot again. STATUS now reads the counters directly after the same
authorization. It takes the checked index as its sole input. No other
request can change the slot during this synchronous operation. Both
measurement arms use this path. All eight transport words, rejection
paths, baud and flag semantics, priorities, budgets and client pages
are unchanged. No response cache or new authority is involved.

## Host scope

The [dispatcher test](../../../../tests/platform/log_serial_driver.c)
alternates reads from a reassigned slot with denials to its prior owner
for 256 states, including RX wrap and full-width TX. It checks reply
tails after each operation. [GCC](gcc.txt) and [Clang](clang.txt)
passed with ASan and UBSan. [Host tests](host.log.gz) passed.

For the [microbenchmark](status.c), compare 63c4ac87 and this change,
using the new test source in both. From each source root, set evidence
to the absolute directory containing this report. Run each binary five
times on CPU 6 in the order in [ns.txt](ns.txt). The median thread CPU
time for ten million calls with changing RX and validated responses fell
from 37.70 to 20.08 ms with GCC 15.2 and 47.38 to 16.91 ms with Clang 23.
This excludes seL4 IPC, scheduling, UART output and trace delivery.

    "$cc" -O2 -DAGENTOS_TEST_HOST -iquote . -iquote kernel/agentos-root-task/include \
        -I platform/include -fno-strict-aliasing "$evidence/status.c" -o "$tmp/status"
    taskset -c 6 "$tmp/status"
    "$cc" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
        -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include \
        -I platform/include -pthread -fno-strict-aliasing tests/platform/test_log_serial.c \
        tests/platform/log_serial_driver.c -o "$tmp/test"
    timeout 30 "$tmp/test"
    make test-host QEMU_TEST_TIMEOUT=300

## Arm pilots

Use the [lab setup](../trace-thread/README.md), ordinary scheduling
on a shared Linux i9-14900KF host with QEMU 10.2.1 Cortex-A57 virt,
release SDK 2.3.1-agentos-e60776ac-cr2. Run the first command three
times, followed by the second once.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

All three protocol runs and [receive pressure](new-rx.log.gz) passed.
[Median rate loss / p99 latency increase](data.jsonl) in percent,
negative for improvements. Only the first boot met all cost limits.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[new-1](new-1.log.gz)|2 / 0.73|0.25 / -1.14|-0.08 / -1.17|
|[new-2](new-2.log.gz)|5.82 / -14.94|-37.89 / 1.53|-40.89 / -30.74|
|[new-3](new-3.log.gz)|-0.95 / 5736.56|0.66 / -41.34|1.05 / -18.63|

The third boot's traced direct p99 was 1,934,820 guest ticks.
Generation 44 spent 2,281 ticks through the IPC return and 1,932,539
after return, versus 33,150 total at the untraced p99. Elapsed time
includes interruptions. The data cannot attribute that interval to
copy instructions alone.

## Regression and independent series

Use separate trees. The runs overlapped and shared physical cores.
Unset AOS_TRACE_BATCH and AOS_TRACE_REPLAY.

    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

[The series](campaign.log.gz) returned 2. [All 30](series/timings.json)
completed the protocol within the deadline on the same [images](series/images.json).
Only boots 22 and 23 met every cost. The limits remain strictly below
5% median rate loss and 10% p99 increase. Misses can overlap.

|Scope|Rate misses|p99 misses|Both limits passed|
|---|---:|---:|---:|
|Direct|13|13|12|
|Batch|10|13|10|
|Combined|12|11|9|

[Order breakdown](series/order.json) shows a higher traced median
in all 30 traced-first direct subsets and only three plain-first
subsets. Direction reversed on 27 boots for direct, 12 for batch
and 13 for combined. Order tracks generation parity. No samples
were removed or reweighted. Compared with the [previous series](../trace-thread/README.md)
this campaign had fewer deadline misses but also fewer full cost passes.
Host CPU placement differed, so the two campaigns cannot isolate
the dispatch change. The host speedup provides no aggregate M3 pass.

[Offline replay](offline.log.gz) reproduced the failure. Timing JSON
matched excluding replay mode, and the other diagnostics matched
byte for byte (excluding result metadata). Reproduce from the repository
root using this report directory as evidence.

    work=$(mktemp -d)
    for i in $(seq 1 30); do
        gzip -dc "$evidence/series/$i.log.gz" > "$work/$i.log"
        cp "$evidence/series/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" make qualification-trace-paired

The [full gate](gate.log.gz) exited zero with 27 Arm virt, 10 RISC-V
virt and 10 x86_64_generic checks including two-guest VNET routing and
durable reconciliation. These are emulator results only.
