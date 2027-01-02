# FIFO polling during grouped trace publication

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Predeclared criteria](criteria.txt) · [Guest and host versions](versions) ·
[Full trial patch](trial.patch.gz) · [Delta from trio](extra.patch.gz)

The [prior short-period series](../trace-trio/) missed batch median
cost on all three runs. The [earlier UART trial](../../dec24/trace-txfe/)
had promising batch medians but unstable direct latency on a different
schedule. Here both arms use 200 µs every 5 ms per requester, serial
service and collector, unchanged priorities 150/225/235, 56 extra refills
and zero flags. Both use the same STATUS fast path and grouped output.
Only the linked serial service changes between the two timed images.

On QEMU virt the candidate checks TXFF before issuing a payload byte.
When TXFE also indicates empty, it uses the observed space for up to
16 writes, assuming an enabled FIFO and one writer. A nonempty FIFO
permits just one write before polling again. No credit survives an RPC.
Full polls still consume the shared stall allowance. Forced-full tests
invalidate credit. Prefixes retain ordinary polling. The test removes
some flag reads, retaining every data register write. It neither counts
actual flag reads on QEMU nor qualifies a physical FIFO.

## Repeat

Use the [isolated lab instructions](../trace-trio/#reproduction) and
the exact [base](base). Use a separate reporting checkout with these
targets. Keep the vendor repositories pinned and the lab clean. Launch
paths may affect build identities. Use fresh captures separately from
the archived replay. The host test applies the control and candidate
to temporary files and compares the additional delta byte for byte.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK FIFO16_SCREEN
    make GUEST_OS=none test-trace-fifo16
    make GUEST_OS=none test-trace-fifo16 CC=clang
    make GUEST_OS=none test-trace-fifo16 CC='clang -fsanitize=address,undefined -fno-sanitize-recover=all'
    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifo16-live SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-fifo16-replay
    make GUEST_OS=none qualification-trace-fifo16-screen

The live series began with the shared frame-group prerequisite. The
new delta check ran separately on [GCC](focused.gz), [Clang](clang.gz)
and [Clang with ASan and UBSan](sanitized.gz). All passed. The live
target now includes this check too. No production service was patched.

## Serial failure checks

After the recorded stock restoration, apply the same private patch
again in the idle isolated clone. Use one process at a time. Run from
the reporting checkout with the exports above.

    gzip -dc docs/qualification/jan01/trace-fifo16/trial.patch.gz > "$work/trial.patch"
    gzip -dc docs/qualification/jan01/trace-fifo16/paired.patch.gz > "$work/paired.patch"
    (
        set -eu
        cd "$TRACE_FRAME_LAB"
        exec 9<.
        flock -n 9
        test -z "$(git status --porcelain)"
        git apply "$work/trial.patch"
        trap 'git apply -R "$work/trial.patch"' EXIT
        for t in test-log-collector-fault test-log-isolation; do
            /usr/bin/timeout -k 10 360 taskset -c 8,10,12,14 make GUEST_OS=none -j4 "$t" QEMU_TEST_TIMEOUT=180
        done
        git apply "$work/paired.patch"
        trap 'git apply -R "$work/paired.patch" "$work/trial.patch"' EXIT
        /usr/bin/timeout -k 10 360 taskset -c 8,10,12,14 make GUEST_OS=none -j4 test-log-rings QEMU_TEST_TIMEOUT=180
    )
    git -C "$TRACE_FRAME_LAB" status --short

## Measurements

Each boot measures 100 ordered generations of direct publication,
64 STATUS calls and the paired sum. The traced and plain order
alternates. Values are median rate loss / p99 growth in percent,
rounded for display. Both must be strictly below 5 / 10 in each
scope. Peak elapsed includes any intervening plain work between
traced direct publication and drain. The limit remains one second.

| Boot | Direct | Batch | Combined | Peak ms |
|---|---:|---:|---:|---:|
| fifo16-1 | 5.12 / −1.27 | 12.01 / 76.16 | 11.14 / 76.17 | 528.78 |
| trio-1 | 1.28 / 1.92 | 3.86 / −36.41 | 0.93 / −36.40 | 800.69 |
| trio-2 | 3.63 / 148.38 | 20.76 / 32.98 | 21.10 / 34.41 | 604.45 |
| fifo16-2 | 3.51 / 85.98 | 5.95 / 39.69 | 8.04 / 39.75 | 753.04 |
| fifo16-3 | −3.61 / −0.43 | 17.24 / 74.75 | 17.02 / 75.44 | 676.53 |
| trio-3 | 1.78 / 57.40 | 17.41 / 1.00 | 11.67 / 2.23 | 701.93 |

All three candidate boots missed both batch thresholds and both
combined thresholds. Only the first control cleared all six. The
shortest peak elapsed belonged to a failing boot. These isolated
runs cannot establish causation or predict performance on a real
UART. Keep stock, retain the [failed 30-boot series](../../dec29/trace-bounded/)
and do not advance this candidate to an aggregate claim.

## Evidence

[Order](order) · [Measured costs](costs.jsonl) · [Replay](replay.gz) ·
[Failed cost gate](screen.gz) · [Guard tests](guards.gz)

The replay binds all eight builds, prior trio captures, paired columns,
RX pressure, protocol, authority, deadlines and the restored stock boot.
It compares the same requester and collector binaries in both groups
and checks distinct serial binaries. Known experimental timed and RX
image identities remain excluded from stock qualification.

The FIFO16_BOUND rows ask whether reducing each traced batch by up to
one period (312,500 ticks, floor one) could clear both limits in a
scope. Rerank all 100 adjusted observations with direct and baseline
times frozen. A number is the minimum uniform cap in ticks. Null means
no feasible cap through 5 ms. All three candidates returned null for
both batch and combined. This bound concerns fixed samples only.
It does not identify scheduler delays or predict another implementation.

[Collector fault](test-log-collector-fault.gz) confirmed 32 retained
drops. [Three isolation probes](test-log-isolation.gz) passed. The
isolation hash covers the last image only. The initial [ring attempt](test-log-rings.gz)
failed the stock host assertion on the number of writes per turn before
any ring image ran. Its hash still names the restored stock image.
[Attempt two](paired-rings.gz) supplied the grouped expectations but
propagated a host CC override to the Arm build, which rejected
-mstrict-align. Moving TEST_COLLECTOR_PAIR into the [private host test
patch](paired.patch.gz) with the existing paired write counts allowed
[host and QEMU checks](recovery.gz) to pass. The extra patch affects
only test_log_serial.c. Both sequences left the [clone clean](restored).

[Earlier replays](prior.gz) passed. The [host suite](host.gz) passed
731 xtask tests with 206 ignored. The strict screen returned Make
status 2 as required for a rejected candidate.

    make GUEST_OS=none qualification-trace-trio-replay qualification-trace-frame-five-replay
    cargo test --locked --offline -p xtask --lib -- same_schedule_does_not_make_serial_images_interchangeable single_period_preserves_direct_tail exchanged_endpoint_periods_cannot_claim_stock private_period_image_cannot_claim_stock_schedule
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

[Duplicate replay](duplicate.gz) returned Make status 2 after replacing
fifo16-3.log.gz with fifo16-1.log.gz in a private copy of the archive.
