# Replaying the live stop sequence

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Acceptance criteria](criteria.txt) · [Input comparison](../live-inputs/) ·
[Reader](../../../../xtask/src/qualification/receiver_series/stages.rs)

## A contradictory stop could pass

The guest result saves request, suspension, activation and activated
times. Moving suspension and activation by the same amount preserves
the reported lower and upper bounds. In a copy of the archived guest36
series, advancing both fields by one microsecond in trial b2 left
[the previous verdict](shift-before.log.gz) green. The controller's
source-irq event still reported the original suspension time.

The reader now pairs each held-write interruption with its cut and
retry or accepted stop. It checks attempt, publication state, number
of occupied list registers and span from the first request. A busy
block request has no valid interrupt list. The last accepted sample
must agree with the final stop. These are consistency checks on local
controller observations. Someone who can rewrite all observations can
still forge evidence.

To reproduce the [rejection](shift-after.log.gz) on the current reader
use Bash and jq. Use 591a79fa for the original behavior.

```sh
p=$(mktemp -d)
cp -r docs/qualification/dec24/guest-period/b{1,2,3} "$p/"
export FENCE_PAIRS="$p/b1 $p/b1/guest $p/b2 $p/b2/guest $p/b3 $p/b3/guest"
make GUEST_OS=none qualification-check-live-fence
f="$p/b2/guest/result.json"
jq '.evidence.final_stop.suspended_us += 1 | .evidence.final_stop.activation_us += 1' "$f" >"$f.new"
mv "$f.new" "$f"
make GUEST_OS=none qualification-check-live-fence
```

## Reading dispatch_stages_us

For held-write transfers with bound input records, each field is
elapsed microseconds ending at the named event. Read the markers in
[reader order](../../../../xtask/src/qualification/receiver_series/stages.rs)
starting at source-write-held. Only the accepted source-irq counts.
The sum is held_to_dispatch. Event times include recording overhead.
The held event follows cut-loop entry and dispatch precedes relay
submission. Do not add the sum to cut_to_submit. The stage times
describe part of that interval. No management host timestamps enter
the subtraction. Checks on the independently saved transfer run
before adding the breakdown.

## Reproduction

On one Linux host use the [live prerequisites](../live-budget/#reproduce)
and [pinned Buildroot profile](../../../../guest-profiles/buildroot.toml).
The acquisition checkout was 591a79fa. Use a separate tree for the
reader. No guest, storage, scheduling or deadline changes were applied.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
unset AOS_FENCE_FIRST AOS_LIVE_RECEIVER_TCG AOS_RESOURCE_INTERRUPT
cargo xtask fetch-guest --profile buildroot.toml
timeout -k 20 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

## Regression checks

The [xtask tests](rust.log.gz) passed 558 library tests with 25 ignored.
The [fence tests](net36.log.gz) passed four integration tests and the
original guest36 series. [Host regression](host.log.gz) and repository
policy passed. The first separate build lacked the ignored Cargo.lock
and [stopped](build-first.log.gz). Copying the exact lock from the
acquisition tree fixed it. A later [compile failure](scope.log.gz)
placed a timing variable in the wrong function. After correcting its
scope the final checks passed.

    cargo test --locked --offline -p xtask --lib --bin xtask
    make GUEST_OS=none qualification-check-live-net36 policy-check
    make test-host

The host run used REMOTEOS_SDL_BIN matching the
[recorded digest](../cm5-join/remoteos-sdl.digest). See
[versions](versions.txt) for the runner hashes in acquisition and
reader order. [Comparison](coverage.txt) of the two executables on
seven held-write archives under docs/qualification/dec24/held-write
used each prefix and runs 1, 2 and 3 as ordered pairs. Output matched
byte for byte for both executables. Prefixes f, n, o, p and r retained
deadline misses. Prefixes a and s still lacked a RAM digest. Repeating
the first fresh pair three times returned [reused resource instance](reuse.log.gz).

## Independent replay

The [archive](receipts.tar.gz) includes the guest and management
records, guest serial logs, provider traces, receiver samples and
schedule sections. Administrative command lines are excluded from
the outer records. Each compiler extract contains the two root task
compile lines. Absolute paths identify the original runs.

```sh
out=$(mktemp -d)
tar -xzf docs/qualification/dec26/live-series-inputs/receipts.tar.gz -C "$out"
p="$out/proof"
export FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest"
make GUEST_OS=none qualification-check-live-fence
```

The shared lab used seven KVM management VMs and two single-vCPU
AArch64 QEMU boards with a 512 MiB Buildroot guest. Separate host
checks used other logical CPUs during portions of the campaign.
Processor assignment did not reserve the machine. No physical host
performance or isolation follows from the emulator results.

## Results

**All three receipts missed the exclusive five-second deadline.**
The [campaign](result.json) ran for 842.995 seconds. Acquisition
and offline Make both exited 2 on timing. The [original replay](acquired.log.gz)
and [updated replay](replay.log.gz) agreed on every preexisting
field after removing dispatch_stages_us and sorting JSON keys.
The [expanded report](series.json) preserves the measured intervals.

|First withdrawal|Held to dispatch µs|Dispatch ms|After submission µs|Application µs|Total transfer µs|
|---|---:|---:|---:|---:|---:|
|Storage|4185222|5170|1300707|6475955|29204763|
|Network|3394446|4155|1544705|5702037|29316148|
|Storage|4536916|5217|1591207|6810168|29279910|

Each pair passed the functional checks, including TCP data, storage
grant and withdrawal, stale access refusal and ownership replay.
Maximum final stop through dispatch upper bound was 3,637,216 µs.
No clock sample moved backwards. The maximum clock gap was 2.510 s
and the maximum disk record gap was 6.560 s. All three management
and guest pairs and the campaign guardian reported scratch removed
and zero remaining children.

|First withdrawal|Import buffers to wrong volume refusal µs|Remaining refusal probes through frequency rejection µs|Frequency rejection to verified FP state µs|
|---|---:|---:|---:|
|Storage|576204|279170|402911|
|Network|85061|255054|270392|
|Storage|582896|288007|286874|

These intervals include QEMU stop and resume and VMM work. The first
and third include [volume reads](../../../../platform/guest-vmm/guest_vmm.c).
They cannot isolate storage latency or attribute it to withdrawal
order. Even subtracting all three intervals from each receipt leaves
each trial above five seconds. This arithmetic assumes every other
interval unchanged and does not justify removing the probes.
