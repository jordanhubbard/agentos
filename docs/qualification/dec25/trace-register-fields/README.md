# Arm STATUS calls with register arguments

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Pilot criteria](criteria.txt) · [Slot change](slot-criteria.txt) ·
[Driver change](both-criteria.txt)

On ed76763c, compare four experimental paired images. Each still sends
eight words through the original endpoint, validates the full response
before narrowing, and returns only validated status and baud in timed
loops. The pressure, ordered decisions, one final signal, 32 drops,
recovery, reservation and one-second checks are unchanged.

* **r** uses CallWithMRs for the first four words and clears the remaining
  words for each request. The [linked code](r.asm.gz) reconstructs the
  slot from four bytes and reloads zeros from the stack.
* **s** adds the [short fixed-size copy](../../dec24/trace-icount/short.patch)
  to r. It has the same serial label and a different system image digest.
* **slot** passes the slot number directly, clears four message words
  with scalar stores and moves the failure path out of line. The
  [linked helper](slot.asm.gz) shrank from 400 to 220 bytes excluding
  the separate failure path. Code size alone cannot predict elapsed time.
* **both** combines slot with a [driver-side encoder](driver.patch.gz)
  after the standard header checks. The driver checks owner and open state
  and returns all eight words including padding. The [host comparison](../trace-direct/check.c)
  matched all 23,040 frames and client states with Clang and GCC under
  address and undefined behavior sanitizers. Follow the compiler commands
  in the [driver experiment](../trace-direct/README.md).

## Reproduction

Use separate disposable copies of ed76763c with the [toolchain](tools.txt)
and the configured Arm SDK. Set D to this evidence directory by absolute
path. Apply one variant at a time from the root of a clean copy.

    case "$variant" in
      r|s) gzip -dc "$D/register.patch.gz" | patch -p1
           cpus=20-23
           if test "$variant" = s; then
             patch -p1 <docs/qualification/dec24/trace-icount/short.patch
           fi ;;
      slot|both) gzip -dc "$D/slot.patch.gz" | patch -p1
           cpus=24-27
           if test "$variant" = both; then
             gzip -dc "$D/driver.patch.gz" | patch -p1
             sed -i 's/lab slot fields/lab both fields/' tests/child-spawn/parent_pd.c
             cpus=4-7
           fi ;;
    esac
    for n in 1 2 3; do
      timeout -k 15 540 taskset -c "$cpus" make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    done

The host ran overlapping QEMU jobs. CPU masks differ across groups.
These trials cannot establish a causal ranking. Each boot used AArch64
virt, one TCG vCPU and a 62.5 MHz guest clock. Files ending in log.gz,
serial.gz, rc and sha256 preserve launch output, board stream, Make
status and built image digest respectively.

## Results

Each cell gives median rate loss / p99 latency increase in percent.
Require strictly less than 5 / 10 across each row. Negative changes
show lower elapsed time in the recorded comparison.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|r1|14.07 / -9.18|-0.04 / -7.95|0.41 / -7.70|
|r2|1.51 / 34.12|0.75 / 2.24|0.67 / 1.66|
|r3|8.99 / 46.27|0.83 / 18.64|0.96 / 18.49|
|s1|0.58 / -4.25|1.47 / -1.15|1.42 / -0.52|
|s2|0.74 / 54.75|1.38 / 101.05|2.59 / 101.06|
|s3|13.52 / -4.75|-72.57 / 18.79|-93.13 / 19.04|
|slot1|2.16 / -36.98|1.00 / -0.31|1.16 / -0.32|
|slot2|4.97 / 1043.45|1.57 / -48.44|1.98 / -48.52|
|slot3|2.96 / -36.87|7.97 / 38.82|4.35 / 38.70|
|both1|4.57 / 971.76|-37.18 / 2.45|-23.88 / 3.62|
|both2|-0.05 / -32.46|19.87 / -1.08|19.80 / 11.25|
|both3|-0.70 / 1501.57|0.16 / 2.68|-0.08 / 2.70|

All twelve completed the protocol. Only s1 and slot1 met every cost.
In s3 the maximum drain reached 62,329,638 ticks (997.27 ms). The
combined plain median was 12,290,014.5 ticks against 6,363,758.5 traced.
The large apparent rate improvement coexisted with a p99 miss.

[Replayed IPC bounds](replay.jsonl) show that in **all six direct p99
misses** the second largest time through IPC return alone was already
at least 110% of the entire control p99. For example, in slot2 at
least two traced calls took 2,839,565 ticks or more through return
against a control p99 of 248,362 ticks. The interval includes
descheduling and validation. Optimizing only append would leave those
misses if the other timings stayed fixed. None of these changes met
the precondition for promotion or a new 30-boot campaign.

On the evidence revision run

    cargo test --locked --offline -p xtask --lib register_pilots -- --nocapture

The replay checks the per-variant image pair, unique samples, post-bind
priorities, pressure, authority, status receipt, recomputed metrics and
exclusion from ordinary qualification. It prints one JSON line per boot.

In a disposable copy, substituting s1 for r3 including the matching
digest and exit status caused the [expected failure](mixed.log.gz).
Both images carry the same label. Restoring r3 reproduced replay.jsonl
byte for byte. The [host suite](host.log.gz) passed and the
[Rust suite](unit.log.gz) passed 554 tests with 15 ignored. These changes
add a host replay test and evidence only. No production OS claim or new
hardware acceptance follows.
