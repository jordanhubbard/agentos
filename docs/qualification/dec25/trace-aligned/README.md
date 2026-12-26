# Arm serial encoding and publication limits

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
[Criteria](criteria.txt), [versions](tools.txt) and [paired setup](../../dec24/trace-paired/README.md).
The [experiment](aligned.patch.gz) changes only disposable builds of 8ba62609.
Keep the production codec and scheduling policy.

## How much time could publication changes save?

Run the new reader against the six [group timing boots](../trace-reservations/README.md).

    cargo test --offline --locked -p xtask --lib publication_floor -- --nocapture

It verifies the schedule, pressure, launch identities, distinct timings,
generation order, slice totals and original metrics. For each generation,
retain the measured direct duration through IPC return and batch duration
through the 64th decision. Sum these **before** sorting for the combined
metric. Keep every plain control and apply the original strict integer
thresholds. Dropping the direct validation and publication and the batch
trailer is an optimistic arithmetic bound only. Those operations remain
mandatory. A changed program could shift scheduling throughout the sample.

|Scope|Observed passes|Passes if those intervals took no time|
|---|---:|---:|
|Direct|1/6|3/6|
|Batch|3/6|3/6|
|Combined|3/6|3/6|
|All|0/6|1/6|

Only slice3 could pass all costs under these assumptions. In slice1,
slice2 and slow1 even the batch p99 through decision 64 exceeds the
control p99 by 17.90%, 40.46% and 45.17% respectively.
[Replay output](floor.log.gz) includes original verdicts and reduced
measurements. The next candidate needs to address work or scheduling
inside the call loop. Optimizing just the final notification cannot
recover the three batch misses with these earlier intervals fixed.

## Local alignment pilot

The existing message type permits four-byte alignment. Align the local
STATUS request and serial reply to eight bytes and check payload addresses
before using fixed-size builtin copies to encode registers. Retain the
byte path for other addresses. This preserves the strict-alignment build,
eight-register ABI, padding, error handling, endpoint badges and scheduling.
The private path assumes the little-endian Arm test target. It adds a
diagnostic marker after sampling, excluding it from ordinary qualification.

[Requester assembly](child_spawn_parent.asm.gz) tests alignment at 0x5938
and loads 64-bit words at 0x5acc. See [control](child_spawn_parent.control.asm.gz).
Text sizes from llvm-size on the paired objects changed from 30,406
to 29,577 bytes for the requester and 6,580 to 6,376 for the service.
These include constants. Control objects were compiled separately with
the paired flags. Object sizes do not measure executed instructions.

The [IRQ run](irq.log.gz) reported 41,608 received bytes, 1,300 rejected
requests and four TX checkpoints. All three paired runs used identical
image identities and passed the protocol and one-second deadlines.
Each cell gives median rate loss and p99 increase in percent. Both must
be strictly below 5% and 10% respectively. No boot met all six costs.

|Run|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](1.log.gz)|−6.39 / 2.01|45.53 / 24.15|44.91 / 24.18|
|[2](2.log.gz)|7.09 / 6.20|32.16 / −17.27|44.21 / −17.31|
|[3](3.log.gz)|−8.79 / −39.20|−14.12 / 23.09|−13.80 / 22.68|

## Reproduction and negative control

Use the updated tests/test_ipc_codec.c with a disposable tree of
8ba62609. Export PROOF as this evidence directory and SEL4_SDK as in
the paired setup. Use a clean workspace for each patch.

```sh
set -eu
gzip -dc "$PROOF/aligned.patch.gz" | patch -p1
for cc in gcc clang; do
    for opt in '' -DAOS_ALIGNED_LAB; do
        "$cc" -std=c11 -O2 -Wall -Wextra -Werror -Wno-unused-parameter \
          -fsanitize=undefined -fno-sanitize-recover=all -DAGENTOS_TEST_HOST \
          $opt -Ikernel/agentos-root-task/include tests/test_ipc_codec.c -o codec
        ./codec
    done
done
for test in test-serial-rx-pressure test-trace-paired test-trace-paired test-trace-paired; do
    timeout -k 15 540 taskset -c 4-7 make -j4 "$test" QEMU_TEST_TIMEOUT=300
done
```

[All four vector runs](vectors.txt) passed. The host bank checks both
legal offsets, guard words around each frame, input preservation and
every output register. In a separate control apply fault.patch.gz alone
and run the Clang command without sanitizers or the lab flag. Flipping
the top bit of MR7 only on aligned inputs passed the [old](old.txt)
12,800 vectors but [failed](new.txt) the expanded test as expected.
The host checks validate encoding only. The QEMU runs exercise actual IPC.
No hardware, production OS change or full system gate is claimed.

[Final make test-host](host-final.log.gz) passed, including the 25,600
codec vectors and the replay. Seven xtask library tests were ignored.
