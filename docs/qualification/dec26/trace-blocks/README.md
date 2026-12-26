# Contiguous batch publication on Arm

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Paired logs, exit statuses and image digests](paired/)

## Decision

Keep production unchanged. All nine boots passed the functional protocol
at 100 paired generations each. Only blocks-3 passed all six cost checks.
Neither candidate met the three-boot criterion for a 30-boot campaign.
[Replay output](blocks-replay.log.gz) includes recomputed timings and
per-generation p99 recurrence. Each cell shows median rate loss / p99
increase as percentages. Negative values mean an improvement. The
strict limits are below 5 / 10 respectively.

| Build | Direct | Batch | Combined | All costs |
|---|---:|---:|---:|---|
| stock-1 | -26.76 / 0.58 | 46.64 / 50.61 | 25.02 / 51.05 | miss |
| stock-2 | -38.19 / -1.85 | 1.29 / 64.76 | 2.27 / 27.34 | miss |
| stock-3 | 3.31 / -90.93 | 44.96 / -48.6 | 5.26 / -48.54 | miss |
| blocks-1 | 4.47 / -7.02 | 2.45 / 24.09 | 2.27 / 24.13 | miss |
| blocks-2 | 4.6 / -96.41 | 5.74 / 19.68 | 4.64 / 0.14 | miss |
| blocks-3 | 4.78 / -4.3 | -0.4 / 7.96 | -1.28 / 4.87 | pass |
| force-1 | -10.49 / -1.05 | 48.3 / 1.74 | 46.78 / 1.69 | miss |
| force-2 | 9.92 / -7.07 | 32.82 / 18.42 | 32.92 / 18.53 | miss |
| force-3 | 0.67 / 1.82 | 48.24 / 15.88 | 48.23 / 15.82 | miss |

Acquisition order was stock-1, blocks-1, blocks-2, stock-2, stock-3,
blocks-3, then force-1 through force-3. All builds ran on one shared
Linux host with overlapping host tests. Image identifiers were stable
within variants and distinct between them. The later three boots reuse
the same stock comparison. Rate losses of 32.82% to 48.30% on the
forced batch rule it out under these conditions. The stock spread
precludes inferring the causal cost of the loop from these samples.

## What actually ran

The trace producer appends a 19-byte status line and a 75-byte
decision batch. Both include the newline. The stock linked requester
calls [memcpy at 0x402650](stock-1-child_spawn_parent.asm.gz) for the
contiguous batch. The experiment groups eight volatile byte stores
per loop iteration for constant lengths from 33 through 96 bytes.
It retains the existing release store, wrap fallback and loss handling.

The [first patch](blocks.patch.gz) increased the size of the inline
helper. Clang emitted [an out-of-line function](blocks-1-child_spawn_parent.asm.gz)
at 0x405030 instead. Both 0x4021d8 and 0x4024f0 call this function.
It takes a dynamic length and calls memcpy at 0x4050c8. Consequently
the first experiment also changed the direct copy path. Its results
cannot be credited to groups of eight stores.

After the first two candidate boots, the [second patch](force.patch.gz)
required inlining. It was applied independently to the original header.
The [linked code](force-1-child_spawn_parent.asm.gz) contains the eight
byte transfers at 0x402620 through 0x402668. The requester has seven
memcpy call sites compared with eight in both earlier images. Static
disassembly confirms code generation and cannot measure path frequency.

## Reproduction

Use the [stock environment](../trace-tune/README.md#reproduction)
and separate disposable build directories starting from 079633b6.
For each candidate apply only its patch from the repository root.
PROOF points at this directory in the checkout with the receipts.

    gzip -dc "$PROOF/force.patch.gz" | patch -p1
    for cc in gcc clang; do
        "$cc" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all -Iplatform/include "$PROOF/check.c" -o "$work/check-$cc"
        "$work/check-$cc"
    done
    make test-log-ring-host
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-objdump -d --no-show-raw-insn _build/qemu_virt_aarch64/child_spawn_parent.elf

Use a writable temporary directory for work. The [host check](check.c)
uses exact source bounds, 21 lengths, all 4,080 starting cursors and
five capacity conditions. Each compiler passed 428,400 whole-page
comparisons per candidate. See [GCC](gcc.log.gz), [Clang](clang.log.gz),
[ring](ring.log.gz), [forced GCC](force-gcc.log.gz),
[forced Clang](force-clang.log.gz) and [forced ring](force-ring.log.gz).
The initial 17-length check was expanded before booting.

## Replay integrity

The [pilot reader](../../../../xtask/src/qualification/trace_calls.rs)
previously decoded the first gzip member and ignored the rest. On a
temporary copy of the [previous archive](../trace-tune/paired/), appending
a compressed failure to stock-1.log.gz [passed](trailing-before.log.gz).
The updated reader requires a single complete member, checks the buffered
input for remaining data and keeps the 8 MiB decoded limit. The altered
[replay failed](trailing-after.log.gz). A unit test also exercises a
one-byte suffix and a truncated trailer. This checks framing, without
authenticating the underlying producer.

    trial=$(mktemp -d)
    cp -r docs/qualification/dec26/trace-tune/paired "$trial/"
    printf '\n[child-spawn-parent] FAIL batch deadline\n' | gzip -nc >>"$trial/paired/stock-1.log.gz"
    SCHED_WORK="$trial" make qualification-trace-tune-replay

The above command must fail. For the unmodified archives run

    make qualification-trace-blocks-replay
    make qualification-trace-tune-replay qualification-trace-reset-replay qualification-trace-release-replay qualification-trace-service-period-replay qualification-trace-admission-replay qualification-trace-residency-replay
    cargo test --offline --locked -p xtask
    make test-host

[Six existing replays](archives.log.gz) passed. [xtask](all.log.gz)
passed 596 tests with 22 ignored. The [host suite](../replay-unlink/host.log.gz)
passed with the optional RemoteOS SDL binary unavailable. The changes
in the production tree affect host qualification only.
