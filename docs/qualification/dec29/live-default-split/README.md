# Separate block and floating-point retry delays on Arm

[Issue 782](https://github.com/jordanhubbard/agentos/issues/782) ·
[Criteria](criteria.txt) · [Control runs and setup](../paired-software/) ·
[Results](series.json) · [Extractable receipts](receipts.tar.gz)

## Decision

Keep the existing defaults. All three planned Buildroot transfers
completed on one Linux host. The original [series check](online.gz)
accepted the functional and retry evidence but failed two application
deadlines. [Make exited 2](split.rc) and [cleanup](result.json)
reported no remaining children. This was a real transfer between
emulated Arm machines with host-supervised network and storage
ownership. It establishes no physical or cross-ISA migration result.

The source used default reservations, the receiver seven-net20. Only
the retry policy changed from the earlier context trials. Each row
had zero backward guest clock samples. Bounds are strictly below
five seconds for both application and final stop through dispatch,
and below sixty seconds for transfer through reply. These intervals
overlap. Application time includes rejected cuts and waiting.

| Withdraw first | Application s | Stop upper s | Transfer s | Block refusals | FP refusals | Wait ms |
|---|---:|---:|---:|---:|---:|---:|
| Storage | 5.547172 | 2.741158 | 29.528404 | 5 | 0 | 1035 |
| Network | 4.279468 | 2.749639 | 28.586937 | 1 | 0 | 69 |
| Storage | 5.337882 | 2.588356 | 28.250170 | 5 | 1 | 1058 |

Trial one used block waits of 69, 138, 207, 276 and 345 ms.
Trial three also took a 23 ms floating-point context wait. The
[controller](../../../../xtask/src/qualification/handoff/checkpoint/fp.rs)
counts the two refusal types independently. The first context control
had three busy refusals and 822 ms of actual waits. The 1644 ms
same-sequence estimate in split trial one assumes five rejections.
It cannot establish what would have happened with a different policy.
Both misses had more than one second of waits. No causal allocation
to host load, order or scheduling follows from these three trials.

## Coverage and reporting

The [reader](../../../../xtask/src/qualification/receiver_series/context.rs)
compares each reconstructed wait against 137 ms times the attempt
number capped at three. A shorter block wait qualifies. Only the
stepped context policy separately requires an FP refusal. The previous
[single-active-guest trials](../paired-software/candidate.json) each
completed a drain poll, but at 381946, 357900 and 357316 µs all three
exceeded the 137000 µs reference. They lacked a shortened retry.

Previously a missing retry could hide a simultaneous timing failure
on stderr. The [verdict](../../../../xtask/src/qualification/receiver_series.rs)
now reports all failed conditions, trial numbers, measured times and
separate refusal counts. Acceptance rules and stdout JSON are unchanged.
The [CLI regression](../../../../xtask/tests/live_migration.rs) requires
the exact prior reports, including the distinction between a coverage
failure alone and a concurrent application miss. [19 migration tests](diagnostic.gz)
and [host tests](host.gz) passed, including 660 xtask tests with
144 ignored. The code was tested in a separate clone while the original
runner measured the series. The two code diffs matched byte for byte.
The [OS gate](../paired-software/gate.gz) applies to the unchanged OS
sources. No new runtime behavior is claimed by the reporting edit.

## Reproduce

Use commit 47de60443fed5aaa7b18d25aa0f08551c64106d5 for the online run,
the [toolchain](../paired-software/versions) and [management and storage
requirements](../../dec24/live-fence/#reproduce). Clear other AOS settings.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20
    export AOS_FP_TARGET_SCAN=planned-parallel AOS_LIVE_BACKOFF=split
    cargo xtask fetch-guest --profile buildroot.toml
    timeout -k 10 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"

Use this branch for replay. The [fresh extraction](archive.gz)
matched the original sorted JSON and returned Make status 2. The
archive omits management commands and keeps console and gateway
lines from transfer.log. Trust the local capture host and filesystem.

    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --offline -p xtask --test live_migration
    dir=$(mktemp -d)
    tar -xzf docs/qualification/dec29/live-default-split/receipts.tar.gz -C "$dir"
    p="$dir/proof"
    FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
