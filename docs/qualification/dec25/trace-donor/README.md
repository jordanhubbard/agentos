# Serial status and collector writes on caller budgets

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Replay](../../../../xtask/src/qualification/trace_donor.rs)

## Results

Keep the production driver active. All three uninstrumented boots
passed batch and combined performance limits and failed direct p99.
Each traced p99 spent at least 3,002,105 ticks through IPC return
(48.03 ms at 62.5 MHz) with just 162–218 ticks remaining through
publication. The peak samples also spent over 3 million ticks in IPC.
The direct misses persist even with zero post-return time at these
observed IPC durations. The [RX boot](rx.log.gz) passed both bursts,
overflow and recovery with the private serial page intact.

Each cell gives median rate loss / p99 increase in percent. All
limits remain strictly below 5 / 10. The root reports the changed
binding so ordinary qualification rejects these images.

|Pilot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](paired-1.log.gz)|2.10 / 24769.16|0.55 / −0.90|0.54 / −0.92|
|[2](paired-2.log.gz)|3.99 / 35748.04|0.48 / 0.21|0.49 / 0.14|
|[3](paired-3.log.gz)|5.38 / 2693.75|0.79 / 1.30|0.84 / 1.30|

In separate observed boots the probe matched 38,400 status transfers
and 600 collector transfers. One collector ReplyRecv required a retry.
Across 300 traced batches there were two tail waits of at least 25 ms,
compared with 20 in the earlier active-service sample. Across all 600
batches the number with any long interval increased from 338 to 531.
Long serial ReplyRecv retry intervals increased from 42 to 372.
The two samples ran at different times on a shared host. A shorter
tail alone does not demonstrate an improvement in service latency.

|Capture|Long tail waits|Batches with a long interval|
|---|---:|---:|
|[1](fund-1.log.gz) [CSV](fund-1.csv.gz)|0|175|
|[2](fund-2.log.gz) [CSV](fund-2.csv.gz)|0|179|
|[3](fund-3.log.gz) [CSV](fund-3.csv.gz)|2|177|

For the [negative control](active.log.gz) reverse donor.patch,
apply [end.patch](../trace-batch-end/end.patch) and rerun a paired
boot with the **same donor plugin** and a fresh AOS_SCHED_OUT.
The original active image and loader hashes matched the earlier
successful active probe. This time QEMU exited 81 at the [budget
check](active.stderr) before completing a window. This check combines
the syscall number, expected scheduling context and nonzero register
condition. The error alone cannot distinguish which predicate failed.

[Replay](replay.log) checks that failure separately from the [external
capture target](new.log). The [prior reader](prior.log) passed too.
The private design still needs adversarial donor exhaustion, blocked
reply, IRQ storm and fault recovery tests before any claim of temporal
isolation. No hardware acceptance or new kernel assurance follows.

## Which context pays

The [previous active service](../trace-batch-end/README.md) had
20 long waits for tail advancement after notification in 300
instrumented traced batches. Every one followed a serial release
entry during Signal. To test separating the two clients' CPU
accounting, the [private root change](donor.patch) binds the
serial scheduling context to its existing IRQ notification, retaining
the startup context and the original 2 ms per 50 ms reservations.
This revisits the [earlier MCS design](../../dec24/trace-donate/README.md)
with the current full-frame protocol, per-client staging pages and
collector. No IRQ or frame moves between PDs.

The [instrumented variant](probe.patch) includes that root change.
At the pinned kernel budget comparison, the observer checks that x5
is the original requester's scheduling context during both Call and
serial ReplyRecv. It checks TCB identities at syscall and transfer
sites. After the 64th transfer, any serial reply must be in the
notification or tail phase. At each such comparison x5 must identify
the collector's context. The transfer must target the collector TCB.
The observer requires two such transfers for a traced batch and
zero for a plain batch. Ordered tagged lines are checked via the
ordinary serial protocol. The observer does not decode the payload.
These checks identify contexts at specific instructions. They do
not attribute every CPU cycle.

[Batch end CSV](../trace-batch-end/README.md) closing rows gain
two fields, collector transfers and collector ReplyRecv budget
retries. The reader checks both window kinds, all original phase
sums, timing uniqueness, image hashes, differential authority and
ordered outcomes. Substituting a single collector transfer in a
traced batch or adding two to a plain batch must fail replay.
Use the observer only in disposable QEMU environments. Its host
has complete emulator authority.

## Reproduction

Use a disposable checkout of 67226723, the [paired build](../../dec24/trace-paired/README.md)
and [pinned QEMU plugin header and kernel](../../dec24/trace-scheduler/README.md).
Use QEMU 10.2.1 Arm virt TCG, one Cortex-A57, release SDK
2.3.1-agentos-e60776ac-cr2 and the 62.5 MHz guest counter.
Export SEL4_SDK and a private absolute SCHED_WORK with qemu-plugin.h.
Point PROOF to this receipt. [Observed sources](observed.gz) and
[pilot sources](pilot.gz) record object IDs before launch.

```sh
set -eu
git apply "$PROOF/probe.patch"
make qualification-trace-batch-budget-probe
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
for run in fund-1 fund-2 fund-3 paired-1 paired-2 paired-3 rx; do
  id="$SCHED_WORK/$run"
  target=test-trace-paired
  case "$run" in
    fund-*) export AOS_SCHED_OUT="$id.csv" ;;
    paired-1)
      unset AOS_SCHED_PROBE AOS_SCHED_OUT
      git apply -R "$PROOF/probe.patch"
      git apply "$PROOF/donor.patch" ;;
    rx) target=test-serial-rx ;;
  esac
  rc=0
  timeout -k 15 540 taskset -c 4-7 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
  echo "$rc" >"$id.rc"
  gzip -nc "$id.log" >"$id.log.gz"
  if test -f "$id.csv"; then gzip -nc "$id.csv" >"$id.csv.gz"; fi
  sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
  test "$rc" = 0
done
```

On the clean reader revision use the following with SCHED_WORK set
to the new captures or to this evidence directory. The funding
reader checks the six paired logs. RX has its own live harness.

```sh
make qualification-trace-donor-replay
SCHED_WORK="$PROOF/../trace-batch-end" make qualification-trace-batch-end-replay
cargo test --locked --offline -p xtask --lib matched_donor -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
```

On the [retained sources](host.gz), [make test-host](host.log.gz)
passed. [xtask](xtask.log.gz) passed 539 tests with 13 ignored.
Both listed external replay tests ran separately through Make.
