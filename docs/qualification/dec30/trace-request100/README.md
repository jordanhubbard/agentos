# Longer requester burst with eight extra refills · #492

[Criteria](criteria.txt) · [Source](base) · [Tools](versions) · [Order](order) · [Trial](req100.patch.gz)

Earlier [kernel observations](../../dec28/trace-kernel-clock/) found
delays before Call acceptance. This private Arm virt QEMU test doubles
both the requester budget and period to 4/100 ms and reduces extra
refills from 56 to eight. Nominal share stays 4%. Serial and collector
remain at 2/50 ms with 56 extra refills. A longer burst can delay
exhaustion but can also increase wait after exhaustion. These runs
cannot separate those changes or identify kernel events.

## Results

[Replay](replay.gz) passed and [screen](screen.gz) exited 2. Each cell
reports median rate loss / p99 growth in percent against the same boot's
plain arm. Strict limits are 5 / 10 before rounding. The last column
counts direct intervals through IPC return of at least 25 ms out of
100 per arm, plain / traced. These timings include descheduling and
exclude batch calls. IPC_EXPOSURE sums the complete long intervals in
guest ticks. No interval is dropped from qualification.

| Boot | Direct | Batch | Combined | Long direct |
|---|---:|---:|---:|---:|
| Stock 1 | -5.88 / 5777.18 | 2.55 / 93.54 | 2.80 / 93.75 | 0 / 2 |
| Stock 2 | 1.79 / 1.42 | 0.25 / -3.86 | 0.34 / -3.53 | 4 / 2 |
| Stock 3 | -2.84 / 10.35 | 0.14 / 46.28 | 0.54 / 46.37 | 3 / 2 |
| Trial 1 | -1.73 / -96.35 | 3.39 / 48.51 | 3.48 / 48.51 | 2 / 0 |
| Trial 2 | 4.52 / 20.00 | 4.04 / 2.20 | 4.39 / -28.80 | 2 / 2 |
| Trial 3 | 7.02 / 538.22 | 2.19 / 83.92 | 2.24 / 83.88 | 0 / 0 |

Six of 600 trial intervals reached 25 ms versus 13 of 600 controls.
Trial 3 still missed direct p99 without any such interval. No trial
passed all costs. Stock 2 alone passed. Keep the stock image and leave
the 30-boot gate open. [RX](paired/rx.log.gz) and the original
[restored image](paired/restored.log.gz) passed protocol checks.
No production schedule change or physical timing claim.

## Reproduction

Use the recorded base in a disposable clone with the pinned SDK.
For each req100 or RX row apply the patch with
`gzip -dc "$e/req100.patch.gz" | git apply -` where e points here.
Run the command below and reverse that patch with git apply -R before
the next row. Leave stock and restored unpatched. Substitute
test-serial-rx-pressure for the RX row.

    timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

On the evidence branch run

    make GUEST_OS=none qualification-trace-request100-replay
    make GUEST_OS=none qualification-trace-request100-screen
    make GUEST_OS=none qualification-trace-phase-replay qualification-trace-repeat-status-replay
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

[Prior replays](prior.gz) passed during development and the final
[host suite](host.gz) passed with 666 focused tests and 152 ignored.
