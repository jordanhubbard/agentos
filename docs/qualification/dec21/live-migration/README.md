# Planned live migration with concurrent writes and timers

[Scope and criteria](../../acceptance.md#planned-live-transfer-under-simultaneous-load-466) ·
[Related qualification](../planned-check/README.md) ·
[Issue 466](https://github.com/jordanhubbard/agentos/issues/466)

## Measurement boundary

Two AArch64 Cortex-A57 virt-10.2 TCG boards on one Linux host ran
the existing seL4 v7 EL0 qualification path. Each board has 2 GiB
and the Buildroot guest has 512 MiB. Local etcd, storage providers,
the controller, host frame mappings, relay and QEMU are trusted.
The private receiver uses seven short service periods and 56 extra
refills. The controller accepts only a compatible idle device cut
and a supported user context. It retries ineligible cuts with a bound.
The guest test process writes pages and records clocks. It does not
coordinate migration. The kernel and the test workload have different
roles. This demonstrates neither arbitrary kernel state capture nor
support for stock distribution images.

[Replay output](series.json) gives raw microseconds and counter values.
Each row links to the underlying result. Times below are seconds,
rounded to milliseconds. Two batches of three ran concurrently
within each batch. Host contention was uncontrolled.

|Run|Setup|Transfer|Stop through dispatch, upper bound|Callback|Disk gap|Clock sample gap|
|---|---:|---:|---:|---:|---:|---:|
|[La](La/result.json)|32.876|21.943|2.996|4.397|5.055|3.075|
|[Lb](Lb/result.json)|32.872|22.190|3.006|4.618|4.951|0.961|
|[Lc](Lc/result.json)|32.276|22.973|3.115|4.327|4.719|0.924|
|[finala](finala/result.json)|37.268|22.739|3.059|4.335|4.488|0.647|
|[finalb](finalb/result.json)|36.863|23.718|2.978|4.094|4.747|0.889|
|[finalc](finalc/result.json)|38.372|23.150|3.110|4.541|4.901|1.752|

Setup includes receiver preparation and boot. Transfer begins after
checking the source is running, before the first disk sync. It ends
on the application receipt and includes workload preparation, two
online disk passes, RAM seed and refresh, retries, final frozen state
and disk seal, independent verification, ownership commit and dispatch.
The maximum including setup was 61.522 seconds. Callback starts at
entry to the cut loop, before its first suspend call. The final stop
bound covers only the successful attempt through dispatch. The
retained TCP peer saw a callback on each run. The timer process
advanced on the receiver. All 4096 tracked pages advanced, with
4317 to 4340 pages refreshed. The guest clock samples had no backward
steps. Neither disk nor clock sample spacing measures CPU stop time.
The 250 microsecond sleep request is not a real-time guarantee.

The [first batch](initial.sha256) preceded the new fault switches.
The [second batch](reader.sha256) includes those switches and the
replay checks. Both overlays are relative to 2827e882fa. The dedicated
reader refused legacy planned data, missing timer, disk or start
events and substituted clock console records. Earlier launch attempts
failed before boot with an empty scan profile due to Make expansion.
The first fault build failed because the options did not reach the
execution plan. Both errors were corrected before the affected runs.

## Failure boundaries

* [Budget](limitB/events.jsonl) reached 2246 advancing indices while
  trying to refresh within 2048 pages. The controller cancelled the
  replica before suspension. The original guest kept making progress.
* [Damage](damage466/events.jsonl) changed destination RAM. Independent
  checks failed before commit. The receiver was reaped and staged-1
  retained ownership. This expected negative run has passed=false.
  There is no automated source resume after this point.
* [Loss](lossB/events.jsonl) killed the receiver after target-2 committed
  and dispatch intent was recorded. The source was already reaped.
  The controller verified fencing and both disk images. No activation
  or recovery followed. This test establishes no continuous availability.

## Reproduction

Use the Linux toolchain and local quorum and storage dependencies in
[the receiver runbook](../../receiver.md#planned-parallel-validation).
Use an initialized checkout on local disk. Start with no AOS overrides.
Each run prints its evidence path. Use three or more unique paths
for FP_RUNS. An otherwise successful series with no shortened retry
fails coverage. Preserve every attempt.

```sh
export TMPDIR=/var/tmp
for i in 1 2 3; do timeout -k 15 530 make qualification-live-migration || exit 1; done
AOS_LIVE_FAULT=limit timeout -k 15 530 make qualification-live-migration
AOS_LIVE_FAULT=loss timeout -k 15 530 make qualification-live-migration
# Expect refusal for the following injection.
AOS_FP_TARGET_SCAN=planned-parallel-damage timeout -k 15 530 make qualification-live-migration
```

Replay the archived evidence separately from new launches.

```sh
p=docs/qualification/dec21/live-migration
FP_RUNS="$p/La $p/Lb $p/Lc $p/finala $p/finalb $p/finalc" make qualification-check-live-migration
cargo test --offline -p xtask --test live_migration
```

M6 remains open for independent physical fencing, real links and storage,
other CPU and device models, unsupported cut states and broader guests.
No cross-ISA, passthrough, crash recovery or zero-pause claim follows.

The [control](control.json) ran on 61b6b44173 with the older seven
profile and no page timer. It is excluded from the live series.
[Checks](checks.txt) include 45 QEMU checks from make gate on the
migration overlay and two replay tests. The host checks, SATA test and
cargo test also passed. The simulator gate used Microkit SDK
2.3.1-agentos-e60776ac-cr2. Initial errors are [retained](initial-errors.txt).
Physical acceptance is deferred in [#468](https://github.com/jordanhubbard/agentos/issues/468).
