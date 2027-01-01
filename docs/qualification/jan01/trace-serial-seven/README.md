# Serial at 280 µs every 7 ms under paired pressure

[Criteria](criteria.txt) · [Pilot patch](trial.patch.gz) · [Launch](live.gz) ·
[Guest log](seven-1.log.gz) · [Image](seven-1.sha256) · [Linked binaries](seven-1.elf)

The first boot exceeded the one-second direct-to-drain bound at generation
30. The series stopped on this failure. There are no completed distributions
or matched controls for this treatment. The launcher reversed the patch.
The packed image and linked binaries were hashed before the next experiment.
The failure log identifies the same image. It does not contain the terminal
binding marker, so the intended schedule is supported by the private build
and patch only.

At 62.5 MHz the traced direct took 2176 ticks. The intervening plain batch
took 40732015 ticks and the transition took 330. Another 22472474 elapsed
in the traced batch before Signal. That puts the first recorded late
boundary at 63206995 ticks. Signal and the final check added 22287 and 47.
The [final overrun](guard.gz) was 729329 ticks, 11.669264 ms. Even a free
Signal and immediate wake would leave the earlier miss. This observation
cannot establish which thread or scheduling decision caused the delay.

From the reporting checkout use the [same lab](../trace-serial-half/)
with a fresh output directory. The rotation stops on the first failed boot.
Do not reuse its output directory or expect the timing to repeat.

    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-serial-seven-live \
        TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/seven"
    cargo test --locked --offline -p xtask --lib -- seven_ms_deadline --nocapture

The [first reader test](negative.gz) looked for control_kind on the
compact cutoff report and failed. The corrected test separately checks
that report and the detailed launcher diagnostic, rejects a changed
counter and excludes this image from the stock series with either the
real failure code or a substituted success code.
