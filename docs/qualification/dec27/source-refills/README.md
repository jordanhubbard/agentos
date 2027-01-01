# Source guest scheduling refills during live migration

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Tools and hashes](versions.txt) ·
[Extra refills](candidate/series.json) · [Control](control/series.json)

**Keep the default source schedule.** Both series passed functional
replay. All six callbacks missed the five-second deadline. The median
callback time with additional refills was 5.992 s against 5.412 s for
the control. The same number of cut attempts was required in each
matched pair. Extra refill capacity alone did not solve the delay.

## What changed

In the [previous series](../../dec26/resume-ring/) the first serial
trial spent about 772 ms between the backoff event and observing a
held journal write. The subsequent drain took 359 ms. A guest that
blocks frequently can exhaust the space for recording refills on
its seL4 MCS scheduling context. The test varies that space on the
source while holding the guest CPU allocation constant. No counter
here establishes that a particular wait was caused by refill exhaustion.

The optional [QEMU export build](../../../../kernel/agentos-root-task/Makefile)
selects 56 extra refills through the
[shared contract](../../../../kernel/agentos-root-task/include/contracts/guest_scheduling_caps.h).
Guest priority stays at 150 and the budget stays at 25 ms per
100 ms. The monitor retains its own reservation. Each of virtio_blk,
block_pd and blk_virt has 1 ms per 100 ms. Before rebuilding for the
receiver the host checks both guest slots, priority, context size
and authority role in the root and VM manager objects and linked
executables. Replay checks these four records, the requested profile
and the source serial marker. The default source build has no extra
records. The receiver uses seven-net20-guest36 and serial resume logging.

## Measurements

Each campaign ran storage-first, network-first and storage-first.
The extra refill campaign ran first. Times are µs. Hold runs from the
context-backoff event to source-write-held. Drain is elapsed time
inside the busy retry poll. Both are inside cut to submit. The final
four intervals from cut to submit through SYN to receipt sum to the
application time. FIN ends the retained download. SYN opens the
checksum callback. Clock origins and stop bounds are explained in
the [earlier budget report](../../dec26/live-budget/).

|Source and first withdrawal|Attempts|Hold|Drain|Cut to submit|Submit to FIN|FIN to SYN|SYN to receipt|Application|
|---|---:|---:|---:|---:|---:|---:|---:|---:|
|Extra storage 1|2|871891|351506|3890744|476898|1406146|218097|5991885|
|Extra network|4|1022874|456464|4352606|301869|811957|258529|5724961|
|Extra storage 2|2|851305|458715|3950667|458259|1492396|237418|6138740|
|Control storage 1|2|640372|359373|3531110|470578|877724|188618|5068030|
|Control network|4|640846|467249|4640660|485751|802551|215647|6144609|
|Control storage 2|2|871495|457217|4221205|503469|373066|314201|5411941|

The largest absolute difference in paired drain times was 10,785 µs.
Even removing the whole drain from each extra-refill trial would
leave every callback late at the recorded timings. Control network
already exceeded five seconds at FIN. Differences after dispatch
cannot be attributed to the source schedule from these trials.

The largest upper bound on final stop through dispatch was 3.368 s.
Transfers excluding setup took 27.494–28.923 s. Source revocation,
destination grant and revocation, duplicate refusal, held write
recovery, disk checks, retained TCP and application receipts passed.
No finishing clock sample went backward. Maximum disk visibility gap
was 6.643 s. All twelve resource and guest guardians removed scratch
and reported zero remaining children.

One shared Linux host ran seven KVM management VMs and two single-vCPU
QEMU Cortex-A57 boards with 2 GiB each under TCG. The Buildroot guest
retained its 512 MiB configuration, page pressure, journal writer,
download and checksum. The two campaigns shared the controller digest,
management input manifest and receiver image. Each source profile had
one distinct image across its three trials. Placement used CPUs 8 and
10 for the board vCPUs with other threads inheriting 0–15. No exclusive
cores or physical performance guarantees are implied.

## Reproduce

Use the [storage prerequisites](../../dec26/replica-stall/) and
[management setup](../../dec26/live-budget/#reproduce) with matching
CPU topology and no other AOS overrides. Both acquisition commands
exited 2 on the deadline. Inspect each result before proceeding.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
export AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
cargo xtask fetch-guest --profile buildroot.toml
AOS_FP_SOURCE_PERIOD=live-100-refill timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
AOS_FP_SOURCE_PERIOD=live-100 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

Both [candidate](candidate/offline.log.gz) and [control](control/offline.log.gz)
replays reproduced the archived series JSON byte for byte and exited
2 on the application deadline. Each archive omits outer command events.

```sh
for mode in candidate control
do
  d=$(mktemp -d)
  tar -xzf "docs/qualification/dec27/source-refills/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
done
```

## Failure injection and regressions

From separate extra-refill extracts, alter trial 1 and rerun the
offline command. All five failed before the deadline verdict.

* [Stale manager](stale.log.gz) replaced source-vm_manager.elf.schedule
  with the receiver record.
* [Missing object](missing.log.gz) removed source-rt_main.o.schedule.
* [Wrong count](marker.log.gz) changed 56 to 55 in the export marker.
* [Duplicate](duplicate.log.gz) appended another copy of that marker.
* [Event mismatch](event.log.gz) changed the source schedule priority to 151.

Using the control for the second pair alone also
[failed](mixed.log.gz) on differing execution images.
The [unit test](unit.log.gz) alters each field of each compiled record.
[Full Rust tests](all.log.gz) passed 633 with 33 ignored using
`cargo test --locked --offline -p xtask`.

[Host tests](host.log.gz) and the [OS gate](gate.log.gz) passed.
Use a clean environment with the four-board SDK and set
REMOTEOS_SDL_BIN to the [pinned SDL client](../../dec26/cm5-join/remoteos-sdl.digest).
Run `make test-host` and `timeout -k 30 2000 taskset -c 16-27 make gate`.
The gate recorded 27 Arm, 10 RISC-V and 10 x86-64 QEMU passes.
