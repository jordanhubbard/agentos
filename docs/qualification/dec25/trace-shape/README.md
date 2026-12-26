# Serial STATUS transport and batch latency

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Collector follow-up](quarter.txt) ·
[Environment](../../runbook.md)

## Experimental images

The [last ordinary series](../trace-thread/README.md) had 15 paired
drain failures, 11 before notification. Boot 19 also exceeded the limit
in a plain batch. Test whether reducing the number of registers needed
to carry a STATUS transaction helps both timing arms.

Use disposable working copies of a2d64380 on Linux x86-64, QEMU
10.2.1 TCG, one Cortex-A57 vCPU, Arm virt, 2 GiB, release SDK
2.3.1-agentos-e60776ac-cr2. No guest OS. The i9-14900KF was shared.
Host tests, compilation and the follow-up trials overlapped some
launches. These runs compare configurations under varying contention.
They cannot establish a causal change in cost.

Apply one compressed patch per tree with `gzip -dc FILE | patch -p1`.
All three variants keep the post-bind receipts, 4% reservations, full
refill capacity, 150/225/235 priorities, one-second deadline and 62.5 MHz
counter. They use an IRQ-bound PL011 context and a sporadic requester.
All timed calls go through the existing badge and slot dispatcher.

* [Full](full.patch.gz) uses 1000/25000 µs for all three roles with
  eight-word requests and replies.
* [Regs](regs.patch.gz) uses the same schedule and adds a separate
  label for STATUS with a single zero-extended slot word. Reply label
  carries the result. Four words hold the length, 20 payload bytes
  and four zero bytes. Both timing arms use this experimental encoding.
  The receiver checks the wire length and validates the reconstructed
  fields with the ordinary reply validator. Messages with wrong widths
  or high slot bits get an empty rejection. After timing, the parent
  checks ten malformed cases plus byte parity with full frames for
  nonzero TX and foreign-slot denial. The experiment keeps the legacy
  path. The register count alone cannot prove a kernel fast path.
* [Quarter](quarter.patch.gz) retains the eight-word ABI and changes
  just the collector reservation relative to Full to 250/6250 µs.
  For Full, the three traced batch p99s exceeded their plain counterparts
  by 0.896 to 1.004 reservation periods. This motivated testing a
  shorter collector period without changing its CPU share.

Run full-1, regs-1, regs-2, full-2, full-3, regs-3 and then regs-rx.
Run quarter-1 through quarter-3 followed by quarter-rx in a separate
tree. Select the second command only for RX runs.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

After regs-rx apply the [padding fault](dirty.patch) over Regs with
`patch -p1`. Repeat the first command. Forcing bit 32 in MR3 produced
[register status shape failure](dirty.log.gz) and exit 2. The clean
[Regs RX run](regs-rx.log.gz) passed including overflow and recovery.


## Results

All nine pilots completed. None passed all six limits. The separate
[Quarter RX pressure test](quarter-rx.log.gz) passed. Keep the ordinary
transport and schedule. The [extracted timing rows](data.jsonl) include
one loader and image hash pair per variant. Values below show median
rate loss % / p99 increase % against plain calls within each boot.
Each must be strictly below 5% / 10%, using unrounded values.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[full-1](full-1.log.gz)|3.07 / 1.86|-84.01 / 14.24|-0.48 / 12.26|
|[full-2](full-2.log.gz)|-0.22 / 1.54|1.25 / 12.65|1.62 / 10.88|
|[full-3](full-3.log.gz)|17.3 / -0.59|1.24 / 12.58|1.43 / 11.05|
|[regs-1](regs-1.log.gz)|13.69 / 3043.56|30.12 / 19.49|30.17 / 37.91|
|[regs-2](regs-2.log.gz)|-10.26 / -1.2|28.96 / 36.46|30.07 / 36.43|
|[regs-3](regs-3.log.gz)|22.22 / 0.37|1.28 / 67.98|1.12 / 28.41|
|[quarter-1](quarter-1.log.gz)|3.56 / 0.28|1.23 / 43.42|17.15 / 50.86|
|[quarter-2](quarter-2.log.gz)|7.22 / 2.24|-43.34 / 0.21|-0.23 / 5.19|
|[quarter-3](quarter-3.log.gz)|1.34 / -0.62|0.37 / 24.73|-16.94 / 12.16|

## Checking the saved transactions

The old reader independently checked peer and IPC alternation, and
peer, batch and drain order. It accepted an IPC row moved after the
corresponding batch. The [regression](before.log.gz) reproduced this
on boot 7 of the previous ordinary campaign. The reader now verifies
all four fields in the order emitted by the producer. Adjacent
windows follow drain. Historical transcripts without IPC fields
retain the older order. Signed or zero-padded ticks and generation
numbers are rejected. Timing triples still normalize whitespace
between values for duplicate detection.

The [initial implementation](all.log.gz) failed the historical
duplicate-wrapper regression by rejecting repeated spaces before
comparing samples. The corrected [Rust tests](final-xtask.log.gz)
passed with 580 tests including the filtered subprocess and 15 ignored.
[Host tests](final-host.log.gz) passed.

    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300

[Unchanged replay](offline.tar.gz) retained all 14 completed boots,
16 failures and four all-cost passes. Timing JSON matched the archived
report after removing the replay flag and all remaining reports
except result metadata matched byte for byte. In the [modified
copy](moved.tar.gz), boot 7 failed for out-of-order paired timing
fields. Both commands returned 2 as expected. Use the following
commands from the repository root.

    work=$(mktemp -d)
    a=docs/qualification/dec25/trace-thread/series
    for i in $(seq 1 30); do
        gzip -dc "$a/$i.log.gz" > "$work/$i.log"
        cp "$a/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" timeout 240 taskset -c 24-27 make qualification-trace-paired
    sed -i '/^peer-ipc 1 / {h;d;}; /^batch-ticks 1 /G' "$work/7.log"
    AOS_TRACE_REPLAY="$work" timeout 240 taskset -c 24-27 make qualification-trace-paired

A [fresh ordinary launch](ordinary.log.gz) with the corrected reader
passed the protocol. Direct, batch and combined median rate losses
were −2.03%, −4.72% and −3.78%. The respective p99 increases were
540.61%, 19.96% and 20.00%, all misses. No experimental image,
replay or isolated launch counts toward a new ordinary campaign.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
