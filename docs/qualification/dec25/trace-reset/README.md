# PL011 reply reuse under paired pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Previous study](../trace-release/README.md)

## Decision

Keep the production driver unchanged. The [candidate](lazy.patch.gz)
resets length at receive and relies on STATUS and WRITE to initialize
every byte they declare. The encoder writes all eight words. Generic
requests keep the full clear since OPEN quota errors set a four-byte
code but return an eight-byte structure including an implicit zero slot.
A blanket removal of initialization could leak stale data.

The [stock disassembly](stock1.asm.gz) clears 56 bytes at 0x400710,
0x400718 and 0x40071c after receive. The [candidate](lazy1.asm.gz)
stores a single zero word at 0x400714 on that path. The compiler also
changes branches and register allocation. These measurements compare
whole binaries on a shared host and cannot isolate store cost.

The [new host regression](../../../../tests/platform/test_serial_stall.c)
calls the STATUS and WRITE helpers directly. For every byte seed it
checks all eight encoded registers and the TX count for STATUS,
successful and stalled WRITE, and foreign STATUS and WRITE. This avoids
the full initialization in the host dispatcher. Both [GCC](gcc.log)
and [Clang](clang-21.log) passed with address and undefined behavior
sanitizers. In a private copy changing the last encoder store to
`mr[7] = rep->data[47];` and running only check_reused_reply
[failed the exact frame assertion](leak.log) with exit 134 as required.

## Reproduction

Use base b97cace2 and the new host test and replay code here. Follow
the [prior toolchain](../trace-release/README.md#reproduction) on
Arm virt with one TCG Cortex-A57, 2 GiB, the ordinary 62.5 MHz guest
clock and the unchanged service budgets. Run sequentially, alternating
stock and a disposable tree patched with the decompressed patch in the order
stock-1, lazy-1, lazy-2, stock-2, stock-3, lazy-3. Host regression and
build tasks overlapped some boots. Save stdout and stderr as
paired/NAME.log.gz plus exit status in NAME.rc and the sha256sum line
in NAME.sha256. Use the same build path to reproduce image identities.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    llvm-objdump -d --no-show-raw-insn _build/qemu_virt_aarch64/serial_pd.elf
    make qualification-trace-reset-replay
    make qualification-trace-release-replay
    cargo test --offline --locked -p xtask
    make test-host

With compiler set to gcc and clang-21 in the disposable candidate tree

    "$compiler" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
        -iquote kernel/agentos-root-task/include tests/platform/test_serial_stall.c -o "$tmp/tx"
    timeout 30 "$tmp/tx"

## Results

[All six boot records](paired/) passed protocol checks and the one-second
deadline. Each cell shows median rate loss / p99 latency increase in
percent, with strict limits below 5 / 10 respectively. Each boot uses
100 generations. Negative values indicate a lower measured cost with
tracing enabled in that sample.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
|stock-1|-2.51 / 2952.77|32.08 / 46.33|47.06 / 46.51|
|lazy-1|9.98 / -97.45|3.63 / 0.75|3.53 / 0.78|
|lazy-2|-0.15 / -92.88|0.80 / 0.89|-0.12 / -23.50|
|stock-2|1.70 / 2723.85|4.19 / 0.78|4.18 / 0.89|
|stock-3|-6.77 / 681.25|11.83 / 36.09|12.89 / 36.08|
|lazy-3|4.45 / 6.87|2.94 / 80.87|3.54 / 80.04|

Only lazy-2 passed all six limits. Direct median latency in lazy-1
went from 3,301 to 3,667 ticks. In lazy-3 the batch p99 went from
3,046,699 to 5,510,590 ticks. The three stock direct IPC traced p99s
alone exceeded 110% of the entire plain direct p99 on their respective
boots. The candidate missed both a median and a tail gate on different
boots. Do not promote to 30 boots or infer an aggregate improvement.

The [replay](replay.log.gz) recomputed the launcher metrics from
each transcript, checked the schedule, status receipts, idle slot and
image consistency, and required six distinct timing series. Replacing
lazy-3.log.gz with lazy-1.log.gz in a disposable copy of paired
[failed](repeated.log.gz) on duplicate timings. Replay success indicates
evidence consistency even when costs exceed limits. The
[prior replay](previous.log.gz), [xtask](xtask.log.gz) and
[host tests](final-host.log.gz) passed in a local build copy. The
optional RemoteOS SDL binary was absent. The ignored replay tests
were invoked separately. Only tests, replay support and evidence
change in the repository. No hardware or new runtime assurance claim.
