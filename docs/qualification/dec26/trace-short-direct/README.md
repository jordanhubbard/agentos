# Short direct records with unchanged batch decisions

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Trial patch](short.patch.gz) · [Six boots](paired/)

The [earlier packed trial](../../dec24/trace-rerun/README.md#packed-trace-lab)
changed both records. Here only the 19-byte direct event becomes five
bytes in the ring. P and three decimal digits plus newline represent
a validated STATUS for generation 001 through 100. The collector uses
the configured child_spawn_parent name and expands this code before
UART output on both the private fragment and shared transmit paths.
The writer can still lie about its own results. The collector still
charges one record per event. Short records could increase output per
full ring, so this encoding stays in the experiment.

## Observations

The three short boots all met direct throughput. Traced median time
after STATUS return ranged from 82.5 to 89.5 ticks compared with 97.5
to 115 for stock. This includes validation and any descheduling. It
does not establish a general speedup. Only the third boot of each
build passed every limit. The second short boot exceeded the p99
threshold by STATUS return in generations 43 and 54. Neither reducing
direct publication to zero nor excluding that time can fix the separate
batch misses on the first two boots with the other timings held fixed.

Each cost cell gives median throughput loss / p99 latency increase
in percent. Strict limits are 5 and 10 respectively. Negative numbers
mean faster traced samples. Post gives plain / traced median ticks
after return. Maximum drain is in 62.5 MHz ticks.

| Boot | Direct | Batch | Combined | Post | Max drain |
|---|---:|---:|---:|---:|---:|
| stock-1 | 2.39 / −25.99 | 5.0152 / −5.25 | 4.51 / −3.18 | 30 / 97.5 | 6199857 |
| short-1 | 0.62 / −92.51 | 42.51 / −11.57 | 8.51 / −11.01 | 31 / 82.5 | 9001896 |
| short-2 | 3.69 / 18.49 | 7.32 / −29.24 | 3.93 / −24.34 | 27.5 / 89.5 | 8220853 |
| stock-2 | −5.66 / 59.93 | −2.61 / −4.26 | −2.61 / −4.24 | 34 / 115 | 9445214 |
| stock-3 | 0.92 / −7.19 | 1.28 / 3.72 | 1.69 / −26.72 | 33 / 102 | 9381376 |
| short-3 | −1.12 / −25.08 | 2.01 / −44.95 | 2.02 / −1.86 | 30.5 / 85 | 6151657 |

All 600 generations passed the protocol and one-second deadline.
No new 30-boot campaign or production change follows from these costs.

## Reader regression

The [original reader](before.log.gz) allowed an additional tagged
P001 line without a reset escape to disappear. Both live and offline
pressure checks now require canonical framing on any line containing
the exact bracketed producer tag. The optional cyan prefix remains
supported. This deliberately rejects interleaved or ambiguous text.
It cannot authenticate logs. Inserting that extra line immediately
after readiness in short-1 [failed at record 2](reject.log.gz).

The [unit suite](unit.log.gz), [host suite](host.log.gz),
[19 earlier pilot replays](regressions.txt) and
[historical series checks](replay-phases.log.gz) passed.
In the [117 earlier observations](archive.txt), 25 of 45 direct rate
misses and 33 of 34 direct latency misses had already occurred by
return. These observations include different schedules and images.
They describe existing captures and do not count as fresh boots.

## Reproduce

Use the [four-board setup](../../runbook.md) on 6609e5c4, QEMU
10.2.1 TCG Arm virt with one Cortex-A57, release Microkit
2.3.1-agentos-e60776ac-cr2 and Clang 23. Set PROOF to the absolute
path of this directory in the review branch. In a disposable checkout
use the order in the table. Apply the patch for short runs and reverse
with git apply -R before returning to stock. Capture stdout and stderr,
exit status and image digest per run. Other host checks overlapped some
boots. All six
were rechecked with the same final reader.

    gzip -dc "$PROOF/short.patch.gz" | git apply
    for cc in gcc clang
    do
        make test-log-ring-host GUEST_OS=none CC="$cc -DAGENTOS_TRACE_PAIRED -fsanitize=undefined -fno-sanitize-recover=all"
    done
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

The [first host command](gcc.log.gz) leaked sanitizer flags into the
guest-profile tool build. GUEST_OS=none skips that resolution. The
expanded test initially retained a [second cursor](cursor.log.gz)
and [byte count](count.log.gz) across cases. Resetting both restored
the original assertions. [GCC](host-gcc.log.gz) and [Clang](host-clang.log.gz)
then passed all ring offsets, generation bounds, split records and
foreign producer checks. On the unpatched review branch run

    make qualification-trace-short-direct-replay
    make qualification-trace-direct-phases
    cargo test --locked --offline -p xtask --lib
    make test-host

[Replay](pilot.log.gz) validates both loader and OS digests, pressure
ordering, outcomes, recovery and timing calculations. A successful
replay preserves the measured cost misses.
