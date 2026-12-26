# Host executable identity in fenced transfers

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Acceptance criteria](criteria.txt) · [Checks](checks.txt) ·
[Guest scheduling control](../guest20/)

The remote controller launches a second Make target to transfer the
guest. Cargo can rebuild the worker between those launches. Management
source hashes and receiver image identity alone cannot establish that
two trials used the same controller build.

The [remote controller](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
records a digest of its running Linux executable and passes it through
Make. The [checkpoint worker](../../../../xtask/src/qualification/mod.rs)
checks its own /proc/self/exe before guest setup and records the digest.
[Replay](../../../../xtask/src/qualification/receiver_series/fence.rs)
requires the same digest on both sides and across the series. Historical
pairs with neither marker can only be combined with other historical
pairs. A worker that predates the check cannot enforce it at startup.
Pair replay catches a missing marker on one side. Local logs, the
environment and the toolchain remain trusted. Removing all markers
from every record could make a series look historical. The digests
do not establish remote attestation or identical runtime conditions.

## Procedure

Use the [lab prerequisites](../live-budget/#reproduce), including
management dependencies, the SDK and both storage filters. Each run
uses the storage-first withdrawal order on one host with seven KVM
management VMs and two QEMU Arm boards. The workload includes a held
journal write on the source and a 512 MiB Buildroot guest.

For the optimized experiment use a separate checkout at 9cb00555 and
apply the decompressed opt.patch.gz with git apply. The override sets
opt-level 2 only for xtask in the dev profile. The [process sample](processes.sha256)
records the six running xtask processes in the test directory during the
trial. Their hashes match the [optimized binary](binary.sha256). For
the integrated check use this revision with the default build settings.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_FENCE_FIRST=storage
cargo build --locked --offline -p xtask
cargo xtask fetch-guest --profile buildroot.toml
timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence
```

For a rejection before setup use the same exports on this revision.
The recorded digest from the other build must differ from the local
binary. The [observed failure](wrong-worker.json) took 70 ms with zero
children remaining and no guest build.

```sh
dir=docs/qualification/dec26/live-host
tmp=$(mktemp -d)
AOS_REMOTE_LANES="$tmp" AOS_LIVE_RUNNER_SHA256=$(cut -d' ' -f1 "$dir/binary.sha256") \
  timeout -k 10 200 taskset -c 0-15 make qualification-live-migration
```

## Results

|Trial|Application µs|Final stop through dispatch upper bound µs|FIN to SYN µs|Transfer µs|
|---|---:|---:|---:|---:|
|[Prior control](../guest20/contract.json)|6224313|2870749|719631|27231432|
|[Optimized host](optimized.json)|5779830|2650208|1259270|29407242|
|[Default host with executable check](bound.json)|6279737|2753283|972313|28875555|

The source and receiver image hashes were identical across the three
runs. Both new transfers recorded atomic readback, replayed ownership,
denied writes and zero backward guest clock samples. Maximum gaps
between disk records reached 5895868106 and 6320281551 ns. Both Make
commands exited 2 on the application deadline. The optimized pilot
dispatched in 3895 ms and the checked default in 4358 ms. Neither
leaves enough time for the observed response. The trials do not isolate
a compiler effect. Keep the default build. No three-run timing claim
or physical-host qualification follows.

The archives contain the selected runtime receipts with management
commands removed. To reproduce rejection of mixed generations use the
following commands on this revision. The checker should exit with
"mixed live runner builds" before producing a series report.

```sh
out=$(mktemp -d)
for label in optimized bound
do
    tar -xzf "docs/qualification/dec26/live-host/$label.tar.gz" -C "$out"
done
a="$out/proof/bound"
b="$out/proof/optimized"
FENCE_PAIRS="$a $a/guest $b $b/guest $a $a/guest" make GUEST_OS=none qualification-check-live-fence
```

The additional replay trials in checks.txt used separate extracted
copies. Control repeats the bound pair. Missing renames the guest
marker without changing file length. Swapped replaces only the worker
digest. Duplicate appends the controller marker again. Altered
substitutes the optimized digest in both halves of one bound pair.
These are deliberate edits to test the reader.
