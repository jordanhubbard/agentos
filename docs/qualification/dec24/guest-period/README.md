# Receiver CPU reservations during fenced ARM migration

[Issue 497](https://github.com/jordanhubbard/agentos/issues/497) ·
[Criteria](../../acceptance.md#primary-receiver-cadence-497) ·
[Original grouped transfers](../stream/README.md#grouped-writes) ·
[Scheduling authority](../../../TCB.md)

The previous grouped trials spent at least 1.04 to 1.44 seconds from
dispatch to application response. Test whether shorter intervals for
replenishing the guest scheduling context make that delay more consistent.
Keep the source running with the same reservations. The two new profiles
start with distinct contracts. Neither changes the reservation of an
already admitted guest.

|Receiver|Guest zero|Primary monitor|Each of net_pd and net_virt|Guest one|
|---|---:|---:|---:|---:|
|Original seven-net20|40/100|1/10|0.2/20|25/100|
|c · seven-net20-guest10|4/10|1/10|0.2/20|25/100|
|b · seven-net20-guest36 selected|3.6/10|1/10|0.6/20|25/100|

Entries are budget/period in ms. Each of the other five services keeps
1 ms in 100 ms. Guest zero and the two network services sum to 42% in
every case. This arithmetic says nothing about schedulability of the
whole system, available cache, interference from other tasks or actual
CPU consumption. Shorter periods can increase kernel overhead.

The [initial allocation](../../../../kernel/agentos-root-task/src/main.c)
and [VM manager](../../../../platform/include/platform/guest_scheduling.h)
select both budget and period from the [same client contract](../../../../kernel/agentos-root-task/include/contracts/guest_scheduling_caps.h).
The build must set flags on both objects. Check the
[compiler lines](b1/guest/compiler.txt) and [root serial markers](b1/guest/scheduling.txt)
together. The legacy receipt fields short_vcpu and short_monitor_only
describe the common short pair and monitor-only build options.
The primary override is identified by receiver_period and the guest
extra refills line. It retains 56 extra refills. Serial replay refuses
the original 40/100 marker for b, the new marker for the original
profile and a one-microsecond budget change.

## Reproduce on QEMU

Use the [management and ARM setup](../live-fence/README.md#reproduce)
and [qualification lock](../../dec23/guest-disk/qualification.lock).
Use separate private Linux checkouts for each profile. One host ran
seven management VMs and two ARM TCG boards with a Buildroot Linux
guest using 512 MiB RAM, Cortex-A57 and the v7 EL0 migration ABI.
The default gate, the soak and other lab work overlapped some trials.
Results do not isolate a causal performance effect.

Run `make qualification-check-live-net36` in an ordinary checkout to
test the archived fixtures and replay b without starting QEMU. For
fresh trials use the following in disposable clones. Reverse the
[redistribution](redistribute.patch) only for the 40% control.
The two worker patches are confined to this lab. Use the corresponding
replay binary for each profile.

```sh
set -eu
cp docs/qualification/dec23/guest-disk/qualification.lock Cargo.lock
s=docs/qualification/dec24/stream
git apply --exclude=tools/management/guest_io.h "$s/challenge.patch"
git apply "$s/combined-worker.patch"
export AOS_LIVE_PERIOD=seven-net20-guest36
# For c only, also run the next two commands.
# git apply -R docs/qualification/dec24/guest-period/redistribute.patch
# export AOS_LIVE_PERIOD=seven-net20-guest10
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RECEIVER_CPU=1 AOS_FP_TARGET_SCAN=planned-parallel
export AOS_LIVE_BACKOFF=drain AOS_RESERVED_EVENTS=1
export AOS_LIVE_HOLD=1 AOS_FP_SOURCE_PERIOD=live-100
make test-guest-scheduling-host
cargo xtask fetch-guest --profile buildroot.toml
make qualification-live-fence-series
```

Run the [arbiter interruption commands](../live-fence/README.md#failure-injection)
with these exports. A series owns three lab deployments ordered by
first withdrawal of storage, network and storage. Preserve timing
failures. Replay ordered pairs with the matching profile code.

```sh
prefix=b  # c in the control checkout
export FENCE_PAIRS=
for i in 1 2 3
do
  d=$PWD/docs/qualification/dec24/guest-period/$prefix$i
  FENCE_PAIRS="$FENCE_PAIRS $d $d/guest"
done
make qualification-check-live-fence
```

## Results

Times are microseconds. The transfer must finish below 60 seconds,
the final stop through dispatch and application gap each below 5
seconds. The application clock starts before holding the next
journal write. The first attempt must encounter a busy export,
release the real write and prove its durable completion before
withdrawal. The controller checks refusal over the retained network
connections before grant and again after takeover.

|Run|Transfer|Stop to dispatch|Application gap|Attempts|Drain polling|Verdict|
|---|---:|---:|---:|---:|---:|---|
|[c1](c1/transfer.json)|21439574|2734621|4469699|2|59624|Pass|
|[c2](c2/transfer.json)|22501966|2741894|5439424|3|57601|Miss|
|[c3](c3/transfer.json)|22195095|3006060|4839325|4|55578|Pass|
|[b1](b1/transfer.json)|21283046|2530632|4307864|3|57427|Pass|
|[b2](b2/transfer.json)|21902926|2631082|4589403|2|59844|Pass|
|[b3](b3/transfer.json)|20986112|2659637|4328070|2|57883|Pass|

|Run|Before final stop (µs)|Stop through dispatch upper bound (µs)|Dispatch to receipt lower bound (µs)|
|---|---:|---:|---:|
|c1|788378|2734621|946700|
|c2|1075105|2741894|1622425|
|c3|744939|3006060|1088326|
|b1|955367|2530632|821865|
|b2|909917|2631082|1048404|
|b3|1017362|2659637|651071|

Dispatch has millisecond resolution. Use the end of that millisecond
for both bounds. The [control series](guest10-series.json) failed on
the second application gap. The [selected series](net36-series.json)
passed all three transfers including forced retries and [cleanup](net36-result.json).
[Mixed contracts](mixed.log) were rejected. The guest retained its
TCP session and passed dirty memory, journal and monotonicity checks.
The gaps show an observable service interruption even with continuity
of guest state. These measurements cannot predict a tail percentile.

In the selected [before](net-loss-before/result.json),
[during](net-loss-during/result.json) and [after](net-loss-after/result.json)
grant interruptions the inner release failed as required. No receiver
was dispatched. Only the last case consumed a blocked receiver frame.
The [control](loss-before/result.json) also exercised
[mid-grant](loss-during/result.json) and [post-grant](loss-after/result.json)
loss. Both profiles use the [same fencing protocol](../live-fence/README.md#release-sequence)
including controller loss, independent withdrawals and stale requests.
The common host remains trusted. The tests establish neither post-grant
recovery nor migration across physical machines or CPU families.

The [selected](redistributed.sha256) and [control](experiment.sha256)
acquisition manifests include the lab workers and the pre-replay
xtask/tests/live_fence.rs from 3e0c3c4990. Restore that file only for
historical hash comparison. It does not build into the running system.

## Regression checks

With the [selected sources](selected.sha256) and ordinary image
defaults, run the following in a separate clean checkout with the
same SDK and dependency lock.

```sh
make qualification-check-live-net36
make test-host policy-check
timeout -k 20 2500 make gate QEMU_TEST_SSH_PORT=14239
```

All [three fixture tests](fixture-replay.txt) passed. A second
clean source export replayed the archived transfers byte for byte.
[Host and policy checks](selected-host.txt) passed and [45 QEMU checks](selected-gate.txt)
passed across ARM (25), x86-64 (10) and RISC-V (10). The earlier
[host](default-host.txt) and [gate](gate.txt) checks used the
[control sources](default.sha256). Neither default gate exercised
the patched worker path. The transfer receipts above cover that path.
