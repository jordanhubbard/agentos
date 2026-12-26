# A pending journal write at the ARM migration boundary

[Issue 497](https://github.com/jordanhubbard/agentos/issues/497) ·
[Acceptance](../../acceptance.md#pending-writes-during-independently-fenced-live-transfer-497) ·
[Lab prerequisites](../live-fence/README.md#reproduce) ·
[Ordinary scheduling trials](../source-period/README.md)

The normal 100 and 250 ms source profiles met the application deadline
in six transfers but never encountered an outstanding block operation.
For this experiment the NBD plugin holds a real journal request on the
source before taking its rotation lock. The guest remains unaware.
The application clock starts before arming the hold. It includes the
wait for the next journal request, every rejected export, source resume,
drain, stop, ownership handoff, dispatch and application response.
The stop bound covers only the final stop request through dispatch.

Require a busy first cut, release and resumed service, a completed
generation on the first drain and one durable 4096-byte completion
for that source PID in the journal range. The write goes through the
same authenticated storage VM and local sync as an ordinary write.
Offline replay checks the provider log against the revoked writer.
The drain observation gives no authority to activate a guest.
The controller retains every existing resource, integrity, TCP and
deadline check. All runs below use the single-host [seven VM topology](../live-fence/README.md),
two QEMU TCG ARM boards, one Cortex-A57 vCPU per board and 512 MiB
Buildroot Linux on the arm64-le-v7-el0 transfer profile. Other
emulator campaigns, builds and the separate soak ran concurrently.

## Reproduce

Use a private local Linux checkout with the lab environment, the
[dependency lock](../guest-disk/qualification.lock) as Cargo.lock
and no other experimental options. Each Make invocation owns three
successive isolated labs. The withdrawal order is storage, network,
storage. An independently replayed deadline miss permits further
observation. A functional failure stops the series immediately.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20
export AOS_FP_TARGET_SCAN=planned-parallel AOS_LIVE_BACKOFF=drain
export AOS_RESERVED_EVENTS=1 AOS_LIVE_HOLD=1
export AOS_FP_SOURCE_PERIOD=live-250  # or live-100 in a separate checkout
cargo xtask fetch-guest --profile buildroot.toml
make qualification-live-fence-series
```

For offline validation pass complete ordered pairs only.

```sh
e=$PWD/docs/qualification/dec24/held-write
prefix=r  # corrected driver, original port selection
export FENCE_PAIRS=
for i in 1 2 3
do
  d=$e/$prefix$i
  FENCE_PAIRS="$FENCE_PAIRS $d $d/guest"
done
make qualification-check-live-fence
```

## Failure evidence and code changes

The first [100 ms trial](b1/guest/events.jsonl) recorded an application
receipt at 7781 ms and failed interval reconstruction. Its TCP trace
covered all 8192 distinct byte positions but repeated positions
1460 through 2919. The 9652 wire bytes fail the exact byte gate.
There are no payloads in this diagnostic. The controller [stopped](hold100-result.json)
after that trial. A separate [frame spacing experiment](spacing.patch)
delayed target ingress before requesting authority for each frame,
capping ingress at 50 frames per second. This patch is diagnostic only.

An independent [driver test](../../../../tests/platform/test_net_host_fanout.c)
exposed a buffer lifetime race. The driver returned an offset, immediately
rewound its empty FIFO and allowed IRQ delivery to overwrite the bytes
before the mux copied them. The interleaving [failed](driver-before.txt)
on the original driver and [passed](driver-after.txt) with delayed reuse.
The driver now waits for the next receive on that handle before
rewinding an empty queue. Odd lengths use byte accesses for the
following length field. No ABI fields, grants or mapped sizes change.
A full FIFO can now drop an additional incoming frame while the last
reply is still borrowed. Drops remain charged to that client. The TCP
observations alone cannot establish the cause of the repeated range.

## Interrupted ownership

Repeat the [loss tests](../live-fence/README.md#failure-injection)
with the 250 ms environment above. In the original driver runs,
arbiter loss [before](h250before/events.jsonl),
[during](h250during/events.jsonl) and [after](h250after/events.jsonl)
grant blocked guest dispatch. The inner failure is intentional.
The [regression](../../../../xtask/tests/live_fence.rs) checks the
release order and negative cases on those archived logs. Run
`cargo test --locked --offline -p xtask --test live_fence`.

Repeat at 100 ms with the corrected driver. Loss [before](h100before/events.jsonl),
[during](h100during/events.jsonl) and [after](h100after/events.jsonl)
grant also prevented dispatch in [all three cases](final-ownership.txt).
One earlier lab [failed to start](during-startup.json) because
[port 45507 was unavailable](during-startup.txt). Only the successful
rerun reached that fault injection.

The split lab previously selected and released a publication port
before starting the network VM. QEMU now binds loopback port zero.
The controller checks the actual listener and guest destination via
the monitor, including the expected management forward. The
[resource lab](port-result.json) used [port 42261](port-events.jsonl)
through publication and revocation. Reproduce with
`make qualification-resource-fence`. The change covers the data
forward in this lab only.

## Regression coverage

* [17 driver checks](driver-sanitized.txt) passed under GCC with
  AddressSanitizer and UndefinedBehaviorSanitizer. Run from the repo root.

  ```sh
  mkdir -p _build/tmp
  gcc -DAGENTOS_TEST_HOST -I platform/include -I . \
    -idirafter kernel/agentos-root-task/include -fsanitize=address,undefined \
    -fno-sanitize-recover=all -fno-omit-frame-pointer -O1 -g \
    tests/platform/test_net_host_fanout.c services/block-driver/virtio_host_transport.c \
    -o _build/tmp/rx-sanitize
  timeout 25 _build/tmp/rx-sanitize
  ```

* [Guest networking](guest-net.txt), [native isolation](native-network-isolation.txt)
  and [guest isolation](network-isolation.txt) passed with
  `make test-guest-net`, `make test-native-network-isolation` and
  `make test-network-isolation`. The first gate with the corrected
  driver hit [an occupied SSH forward](port.txt) during concurrent
  tests. [45 checks passed](gate-rx.txt) on the rerun with
  `make gate QEMU_TEST_SSH_PORT=14237` on [these inputs](regression.sha256)
  before the host publication port change.
* [Final inputs](final.sha256) passed [host checks](host-final.txt)
  with `cargo test --offline --locked -p xtask` and
  `make test-host policy-check`. Ignored tests remain excluded.
  In separate copies of r1, deleting, duplicating or changing the
  peer in the provider sync record [failed replay](negative-replay.txt)
  before deadline evaluation.

## Transfer results

For reproduction apply [original port selection](original-port.patch)
for all series except f. Also apply the [earlier driver](original-driver.patch)
for a, b and p. Use 250 ms for a and s, 100 ms otherwise.
The p runs add [frame spacing](spacing.patch). The g runs use
[grouped writes](../live-fence/group.patch) with [extent checks](group100-bounds.log).
The n runs change [notification ordering](notifyhold.patch).
The o runs change only the [host optimization level](hostOpt.patch)
relative to r. Each patch is a separate experiment. The f runs
use the final source directly.

Only complete observations have rows. All times are microseconds.
Transfer must be under 60 seconds and both stop through dispatch and
application gap under 5 seconds. Attempts include the initial refusal.
The last timing column measures drain polling. A row passing its
limits cannot qualify a series by itself.

|Run|Transfer|Stop to dispatch|Application gap|Attempts|Drain polling|Verdict|
|---|---:|---:|---:|---:|---:|---|
|[a1](a1/transfer.json)|26154238|2454307|5882812|5|452519|Miss|
|[a2](a2/transfer.json)|25256943|2712133|4861877|2|463076|Pass|
|[p1](p1/transfer.json)|25562924|2690835|5339264|3|352055|Miss|
|[p2](p2/transfer.json)|24999766|2593197|5498177|4|353704|Miss|
|[p3](p3/transfer.json)|24475478|2825858|5325396|2|361783|Miss|
|[r1](r1/transfer.json)|24921784|2831517|5368476|3|449440|Miss|
|[r2](r2/transfer.json)|25036166|2730932|5027808|3|456018|Miss|
|[r3](r3/transfer.json)|24705144|2876188|5368433|2|360253|Miss|
|[s1](s1/transfer.json)|26103586|2851000|5979589|3|446141|Miss|
|[s2](s2/transfer.json)|24743533|2878555|5731681|4|460088|Miss|
|[g1](g1/transfer.json)|23430797|2783967|5340724|2|53398|Miss|
|[n1](n1/transfer.json)|27074002|4132163|8166517|3|456023|Miss|
|[n2](n2/transfer.json)|26379222|3967182|6913118|4|328090|Miss|
|[n3](n3/transfer.json)|24640567|2612228|5295068|2|334641|Miss|
|[o1](o1/transfer.json)|28937474|5387286|8449673|2|437290|Miss|
|[o2](o2/transfer.json)|24960852|3181291|5943006|3|444502|Miss|
|[o3](o3/transfer.json)|24749659|2950489|5789696|4|437503|Miss|
|[f1](f1/transfer.json)|27190960|3681247|7430804|4|448955|Miss|
|[f2](f2/transfer.json)|27384924|3528679|6074456|3|423295|Miss|
|[f3](f3/transfer.json)|26891255|3198399|5854035|4|448244|Miss|

Four additional attempts stopped without a valid transfer measurement.
[a3](a3/guest/events.jsonl) repeated bytes 2920 through 4379 and
[b1](b1/guest/events.jsonl) repeated bytes 1460 through 2919.
[s3](s3/guest/result.json) lacked the precommit driver wake and
[g2](g2/guest/result.json) failed to observe the controller disconnect.
Both stopped before the remote cut. The [250 ms control](hold250-result.json),
[100 ms control](hold100-result.json), [250 ms retry](rx250-result.json)
and [grouped run](group100-result.json) cannot establish three transfers.

The [paced](pace100-series.json), [driver](rx100-series.json),
[notification](notify100-series.json) and [optimized](opt100-series.json)
series replayed to the same deadline failures. The opt-level change
did not deliver three passes. The shared host ran other campaigns
concurrently, so comparisons across these runs cannot isolate the
effect of a scheduling or compiler change.

### Where the application waited

The application clock includes time before and after the stop.
For example, r2 exceeded the limit by 27,808 µs despite a 2.731 s
upper bound from final stop to dispatch. The table partitions the
application gap in µs using the latest possible dispatch time from
[the checker](../../../../xtask/src/qualification/receiver_series.rs).
Dispatch is truncated to milliseconds. Add 999 µs to that timestamp
to bound the middle interval above and the last interval below.
The middle and last columns share that rounding uncertainty.
The first column of timings includes waiting for a pending write and
retrying export.

|Run|Before final stop|Stop through dispatch upper bound|Dispatch to receipt lower bound|
|---|---:|---:|---:|
|r1|1154482|2831517|1382477|
|r2|881067|2730932|1415809|
|r3|915811|2876188|1576434|
|f1|1707752|3681247|2041805|
|f2|1100320|3528679|1445457|
|f3|1264600|3198399|1391036|

The [final series](bound100-series.json) preserved the held write,
saw all 4096 pages advance, observed no backward clock samples and
refused the old writer on both resources. Total transfer and final
stop bounds passed in all three trials. Application gaps of 7.431,
6.074 and 5.854 seconds [failed the series](bound100-result.json).
Replaying the archived pairs with `prefix=f` reproduced that failure.
Each lab reported zero remaining children and removed scratch.
These trials establish neither general guest compatibility nor
physical fencing. Keep the deadline and pending-write checks in force.
