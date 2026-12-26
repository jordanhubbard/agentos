# Source storage evidence during fenced migration

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Checks and digests](checks.txt) ·
[Control and environment](../live-budget/)

## Source revocation

The live transfer [reader](../../../../xtask/src/qualification/receiver_series.rs)
accepted three independent changes to the passing guest36 b1 record.
Each altered series returned success including all timing checks.
These are edits to local evidence. No running writer bypass was observed.

|Change to b1|New rejection|
|---|---|
|Append the first successful write after the final denial|Missing terminal source denial|
|Delete the denied source QEMU write|Missing terminal source denial|
|Change the freeze count from 14 to 13 without changing the file size|Write history differs from freeze|

The [provider](../../../../tests/platform/epoch_provider.c) logs successful
writes after local sync. The [controller](../../../../xtask/src/qualification/handoff/checkpoint/volume/epoch/fenced.rs)
counts them before rotating authority. For transfers with a deliberately
held live write, replay now requires the same count for the source PID,
the initial token and journal writes, and a single held completion matching
the immediately preceding sync. Require the retained client's denied
512-byte request followed by the distinct source QEMU process's denied
4096-byte request at 1 MiB. The latter must close the transcript.
The 4096-byte write shape and 32 KiB journal range apply to this workload.
The controller and local logs remain trusted. This check cannot detect
coordinated fabrication or establish physical power-loss durability.

Run from a clean checkout with the [lab dependencies](../replica-stall/).

```sh
cargo test --locked --offline -p xtask --lib held_transfer_binds_provider_tail_and_frozen_count
cargo test --locked --offline -p xtask
make GUEST_OS=none qualification-check-live-net36
make test-host policy-check
```

The full Rust suite passed 604 tests with 33 ignored. The previous
[missed series](../live-budget/replay.json) still fails on the application
deadline with byte-identical output. The unchanged guest36 series passes.

## Shorter replenishment period

The [pilot](transfer.json) used the same host and CPU mask as the
control. Only the source service reservation profile changed.
Each of virtio_blk, block_pd and blk_virt received 500 µs per 50 ms
instead of 1000 µs per 100 ms. All three serial markers matched.
The guest, workload, held journal write, deadlines, storage-first
withdrawal and network challenge were unchanged.

|Measurement in µs|Control|Pilot|
|---|---:|---:|
|Final stop through dispatch upper bound|3141576|2909340|
|Cut loop to application receipt|5300931|6894722|
|Download FIN to callback SYN|331873|1632009|
|Total transfer|27983465|28788644|

The pilot recorded zero backward clock samples and a 5.852 s maximum
disk visibility gap. The deadline failed. One observation cannot isolate
the effect of period from other timing variation. Do not promote the
profile or count the pilot as a qualifying series. No default changed.

For reproduction use a disposable checkout of b24aa2c5 and the
[control setup](../live-budget/#reproduce). Apply the [experiment](source50.patch.gz)
from this directory using its absolute path in PATCH. This build is
specific to the QEMU test. The directory is absent from the base commit.

```sh
gzip -dc "$PATCH" | git apply -
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-50 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_FENCE_FIRST=storage
cargo test --locked --offline -p xtask --lib live_source_period_requires_exact_bindings
cargo xtask fetch-guest --profile buildroot.toml
timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence
```

The [receipts](pilot.tar.gz) retain the guest event reservation, provider
log and serial streams. Management command records are omitted. To test
replay with the new checker in another disposable checkout of this
revision, apply the same patch. Repeating the same pair deliberately
checks rejection of reuse after the first pair validates.

```sh
out=$(mktemp -d)
tar -xzf docs/qualification/dec26/live-source50/pilot.tar.gz -C "$out"
d="$out/proof/pilot"
FENCE_PAIRS="$d $d/guest $d $d/guest $d $d/guest" make GUEST_OS=none qualification-check-live-fence
```

The expected error is `reused resource instance`. The live pilot
and offline negative replay both exited 2 through Make.
