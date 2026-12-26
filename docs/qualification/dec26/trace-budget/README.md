# Moving one millisecond from collector to requester

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Versions](versions.txt) · [Patch](split.patch.gz)

The requester sometimes misses the latency target before STATUS
returns. Could more requester time help without increasing the total
reservation? Stock gives requester, serial and collector 2 ms each per
50 ms. Split gives them 3, 2 and 1 ms respectively. Both reserve 12%
in total, with priorities 150/225/235 and 56 extra refills each.
This changes the individual CPU contracts. The split stays in the lab.

## QEMU observations

Each cost cell shows median throughput loss / p99 latency increase
in percent. Negative means faster with tracing. Each boot has 100
paired generations. The final column measures the longest elapsed
time from traced request through drain in 62.5 MHz guest ticks.
Guest elapsed time includes preemption and can reflect host load.
The observations cannot isolate a hardware effect.

| Boot | Direct | Batch | Combined | Maximum drain |
|---|---:|---:|---:|---:|
| stock-1 | −2.11 / 31.53 | 2.06 / 24.88 | 2.71 / 22.22 | 21919127 |
| split-1 | 11.40 / −96.72 | 3.10 / 26.07 | 3.18 / 26.06 | 25061576 |
| split-2 | −13.90 / 8.50 | 5.27 / 49.48 | 3.74 / 49.47 | 24939640 |
| stock-2 | −1.33 / 6.57 | 4.11 / 24.62 | 4.29 / 25.05 | 21643200 |
| stock-3 | 10.86 / 628.95 | 48.03 / 49.04 | 48.33 / 49.21 | 22038624 |
| split-3 | 6.09 / 11.34 | 47.41 / 46.91 | 46.97 / 46.88 | 28053696 |

All 600 generations met the one-second deadline. No boot met the
batch p99 target. The minimum batch increase for split was 26.07%
against a strict limit of 10%. Stock also varied widely. Keep the
original schedule and leave the 30-boot qualification open.

## Evidence checks

The [initial regression](negative.log.gz) shows the old refill
checker accepted a duplicate binding in isolation. The full schedule
check already caught a duplicate at the start of a line. It missed
a binding following a second prefix. Both ordinary and pressure
checks now reject conflicting fragments. Pilot replay validates the
split schedule before applying common checks and rejects swapped
roles even if the total is unchanged. Neither a second guest prefix
nor a line break is proof of origin.

[Paired captures and the separate RX capture](paired/) include the
launcher report, serial stream, Make exit status and image digest.
The host verifier evolved during collection. Replay with the final
reader checks all logs against the same rules and pinned images.
The separate RX boot verified 41,608 bytes, 1,300 rejections and
four transmit checkpoints. Replay requires the host burst, overflow
and recovery writes in order before the serial transcript. These
samples do not enter the paired comparison.

## Reproduction

Use [these tools](versions.txt). Set evidence to the absolute path of
this directory. On 9242b14b start with stock. Apply the patch only
when switching to split. Pipe it to git apply -R when returning to
stock. In table order run each boot separately.

    export MICROKIT_SDK="$HOME/.cache/agentos/microkit-sdk-2.3.1-agentos-e60776ac-cr2-four-board"
    export CARGO_NET_OFFLINE=true
    # Only when switching from stock to split
    gzip -dc "$evidence/split.patch.gz" | git apply
    # For each paired boot
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

With split still applied after the last boot, substitute
test-serial-rx-pressure once. On the retained branch without the trial
patch, set REMOTEOS_SDL_BIN to the operator build matching
[this digest](../cm5-join/remoteos-sdl.digest) and run the following.

    make qualification-trace-split-replay
    make qualification-trace-quick-replay qualification-trace-short-direct-replay
    make qualification-trace-sporadic-irq-replay qualification-trace-encoded-replay
    cargo test --locked --offline -p xtask --lib
    make test-host

[Host tests](host.log.gz) passed. The [Rust suite](final-unit.log.gz)
passed 552 tests with 33 ignored. [Five capture replays](final-replay.log.gz)
passed separately. Replay success means the measurements and protocol
evidence checked out. Both schedules missed the performance target.
