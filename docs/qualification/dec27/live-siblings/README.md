# Limiting the live lab's use of SMT siblings

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Source hashes and tools](versions.txt) ·
[Previous affinity results](../../dec26/live-affinity/)

**Keep the existing default.** The [candidate](candidate/series.json)
and [control](control/series.json) passed functional replay. All six
application replies missed five seconds. The candidate median was
5.750245 s against 5.902762 s. The network-first reply was slower by
268071 µs. Attempts differed in every pair. The candidate ran first
on a shared host, so this does not establish a causal timing benefit.

## Placement and trust

On this i9-14900KF the source and target TCG threads ran with pins
8 and 10. The new opt-in 8,10-no-siblings mode requires taskset to
exclude CPUs 9 and 11 from the lab. The [launcher](../../../../xtask/src/qualification/handoff/checkpoint/scheduling.rs)
reads the incoming thread mask and the kernel sibling lists for all
four CPUs. The [shared policy](../../../../xtask/src/qualification/vcpu_placement.rs)
requires the expected topology and mask before narrowing affinity.
The launcher confirms the new mask and thread identity through procfs
and QMP. [Replay](../../../../xtask/src/qualification/receiver_series.rs)
checks both placement events against the chosen profile and receiver
sample. Historical profiles reject unexpected topology fields.

This experiment relies on Linux and the local supervisor. The mask
restricts eligibility within this process tree. Other tasks can use
these cores. The observations cannot prove exclusive access, continuous
placement or physical performance. No host service or seL4 budget was
changed. Both arms used the same runner, seven KVM management VMs and
two QEMU Arm boards. Each guest was the same 512 MiB Buildroot workload
with source live-100, held journal write and receiver seven-net20-guest36.

## Results

Times in µs. Application starts at cut-loop entry and includes retries.
Final stop is the upper bound through dispatch. Transfer excludes setup.
[Timing definitions](../../dec26/live-budget/) distinguish the clocks.

|Lab and first withdrawal|Attempts|Cut to submit|Final stop|Submit to FIN|FIN to SYN|SYN to receipt|Application|Transfer|
|---|---:|---:|---:|---:|---:|---:|---:|---:|
|candidate storage|1|3730321|2451060|666042|737164|222605|5356132|26375500|
|candidate network|3|4529629|3480525|451243|558223|211150|5750245|28178260|
|candidate storage|3|4681165|2822680|495510|419322|193250|5789247|27325150|
|control storage|2|4531730|3008659|666765|465411|238856|5902762|28569531|
|control network|1|3914109|2868792|554536|755411|258118|5482174|29590929|
|control storage|6|5135395|3060766|451288|1041679|220092|6848454|28765452|

The third control was already late at submission. Every candidate
submitted before five seconds, but only the first reached FIN before
five seconds. No backward clock samples were recorded in the start or
finish traces. Both [candidate](candidate/result.json) and
[control](control/result.json) guardians reported zero remaining children
and scratch cleanup. Each campaign returned Make status 2.

## Reproduce

Start with the [live lab prerequisites](../../dec26/live-budget/#reproduce)
and the processor topology recorded above. The candidate and control
commands are independent. Run both even if the first misses its target.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_LIVE_RESUME_LOG=serial
cargo xtask fetch-guest --profile buildroot.toml
AOS_LIVE_VCPU_PAIR=8,10-no-siblings timeout -k 25 3400 taskset -c 0-8,10,12-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
AOS_LIVE_VCPU_PAIR=8,10 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

Both [candidate](candidate/offline.log.gz) and [control](control/offline.log.gz)
reproduced their series JSON byte for byte from the archives. The
checker returned 1 on the deadline for each. Archives omit outer command
records. Guest event files retain their 262144-byte reservation.

```sh
cargo build --locked --offline -p xtask
for mode in candidate control
do
  d=$(mktemp -d)
  tar -C "$d" -xzf "docs/qualification/dec27/live-siblings/$mode/receipts.tar.gz"
  _build/cargo/debug/xtask check-live-fence -- "$d"/proof/t{1,2,3}{,/guest}
done
```

In independent copies of the candidate trial one guest event file,
changing the first [pool](pool.log.gz) to 0-8,11,12-15, the second
[sibling record](topology.log.gz) to 8-7 or the source [pin](pin.log.gz)
to 9 each failed replay. Replacing the second pair with the control's
second pair failed on [mixed placement](mixed.log.gz).

[Focused tests](unit.log.gz) passed. The [xtask suite](all.log.gz)
passed 650 tests with 59 ignored via `cargo test --locked --offline -p xtask`.
[Host tests](host.log.gz) passed with `make test-host` and the
[pinned SDL client](../../dec26/cm5-join/remoteos-sdl.digest).
[Policy](policy.log.gz) and `cargo fmt -p xtask -- --check` passed.
No new OS gate was run for this host-side lab change.
