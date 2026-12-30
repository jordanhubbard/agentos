# Completed child yield and aligned direct records (#492)

Rejected. All six marked QEMU Arm boots passed the paired protocol. Zero
met all six cost limits in criteria.txt (strictly below 5% median rate loss
and 10% p99 latency increase for each scope). Keep the production code and
the 30-boot requirement unchanged. This is a screening experiment.

The [CPU observations](../trace-interval-cpu/) implicated the completed
child loop in some tails but did not explain the median. For nonzero
generations only, the cooperative child repeatedly yielded after signalling.
Generation zero retained its fault. No extra authority or parent suspension
was needed. A hostile child can ignore this optimization. For the direct
19-byte contiguous write we peeled up to three bytes, copied four words
via memcpy to aligned destinations and wrote the remaining bytes before
release publication. See trial-parent.gz at 402714, 402720, 402728 and
402780 and trial-child.gz at 400118. Both arms kept the original pressure,
deadlines and decisions. Control used the same phase probes. This combined
experiment cannot attribute an effect to either change individually.

Each cost pair gives rate loss / p99 increase in percent relative to the
same boot's untraced arm. Negative values indicate improvement. The last
columns are the sum and maximum of 100 complete generation lifetimes in
seconds (setup, admission, both probes and teardown at 62.5 MHz).

|Boot|Direct|Batch|Combined|Sum|Max|
|---|---:|---:|---:|---:|---:|
|trial1|3.32 / 9678.53|-1074.07 / 5.09|-1061.47 / 5.74|12.07934|0.29082|
|control1|5.49 / 92.34|74.64 / 74.21|74.53 / 73.91|13.61415|0.33942|
|control2|3.71 / -93.10|21.27 / 0.15|25.99 / -45.31|11.66230|0.33710|
|trial2|6.11 / 85.86|87.01 / 8.49|91.07 / 8.38|11.50946|0.20318|
|trial3|5.38 / -40.17|16.30 / 0.78|16.35 / 0.73|11.40731|0.25100|
|control3|-2.58 / 172.41|25.36 / 3.38|15.16 / 3.38|12.21821|0.34870|
|stock|5.55 / 2190.99|1.49 / 2.10|1.70 / 3.60|unmarked|unmarked|

Large ratios are retained. For example trial1 direct baseline p99 was
27,337 ticks. The restored stock image (659b03f7) passed protocol only.
Silent generation 50 timed out after 125,135,654 ticks inside 995,907,248
teardown ticks. This wait follows both arms. The two-second threshold
starts recovery and does not cap total reclamation time.

## Reproduce

Use the SDK and tools in versions. From a clean checkout at base with
these archives available, apply one patch at a time in the recorded order
(trial, control, control, trial, trial, control). Reverse each before
applying the next. Use silent once for the timeout and no patch for stock.

    w=docs/qualification/dec29/trace-yield-words
    variant=trial
    gzip -dc "$w/$variant.patch.gz" | git apply -
    timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    gzip -dc "$w/$variant.patch.gz" | git apply -R -
    gzip -dc "$w/silent.patch.gz" | git apply -
    timeout -k 10 600 taskset -c 16-23 make -j4 test-serial-rx-timeout QEMU_TEST_TIMEOUT=300
    gzip -dc "$w/silent.patch.gz" | git apply -R -
    timeout -k 10 600 taskset -c 16-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

With the committed tests and stock sources run

    make GUEST_OS=none qualification-trace-yield-words-replay qualification-trace-frozen-child-replay qualification-trace-interval-cpu-replay qualification-trace-bounded-replay
    make GUEST_OS=none test-trace-yield-words CC="clang -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Replay passed, including rejection of substituted hashes and altered
generation numbering. early.gz failed before stock capture was available.
The bounded replay intentionally rejects corrupted evidence. Host xtask
reported 660 passed, 143 ignored. No full OS gate or hardware claim.

The optimized stock and trial ring checks each compare 4,308,480 pages
across offsets, alignments and all partial capacities for 19, 32 and 75
bytes. The concurrent handoff check covers 50,000 paired publications.
clang.gz records an initial coverage assertion failure under sanitizers.
The compiler could skip specialization. Only the additional counted copy
now forces inlining and requires exactly 64,992 specialized writes.
asan.gz records the passing sanitizer rerun. Each run has a sibling rc.
