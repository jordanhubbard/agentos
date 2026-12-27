# Receiver block-service period during live transfer

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Prior TCG trials](../live-tcg-inputs/) ·
[Versions and runner digests](versions.txt)

## Experiment

The [previous timing breakdown](../live-series-inputs/) showed
variable delays on two import steps that read the volume. Shortening
a block service's period could reduce the time spent waiting for
replenishment. It also halves each budget. A smaller budget could
require more replenishments to finish an operation.

The opt-in seven-net20-guest36-blk50 profile gives virtio_blk,
block_pd and blk_virt 500 µs per 50000 µs on the receiver. The control
gives each 1000 µs per 100000 µs. Both retain 1% per service.
Both use the same network, serial, primary VMM and guest reservations.
The root task emits each binding after successful setup. The reader
checks the service names and exact budget and period for all seven
services. The extracted schedule sections describe the guest threads.
They do not measure delivered CPU time or attest the block services.

One Linux host ran seven KVM management VMs and two AArch64 virt-10.2
QEMU boards with default TCG. Each board had one Cortex-A57 CPU and
2 GiB RAM. A 512 MiB Buildroot VM moved with TCP traffic, page pressure
and an outstanding disk write. Migration used CPUs 0–15. A separate
OS gate used 16–27 starting after the pilot receipt. Host and replay
checks used other CPUs during parts of the experiment. The CPU sets
were not exclusive. Load and trial order are possible confounders.

## Pilot

The [storage-first pilot](pilot.tar.gz) dispatched after 4542 ms and
received the application reply after 5901955 µs. This missed the
exclusive five-second deadline. Total transfer took 27365575 µs.
The final stop through dispatch upper bound was 3013889 µs. The
largest disk record gap was 6.196 s. The largest clock gap was
1.008 s with no backward samples. Both guardians reaped all children
and removed scratch. The pilot is excluded from both series.

[Repeating the pilot](reuse.log.gz) three times to exercise the
ordinary checker reached duplicate-instance rejection. Altering
blk_virt to 500/50001 in target.serial [failed earlier](changed.log.gz).
Stripping the four schedule files and compiled_schedule from both
the transfer JSON and image event while preserving the event file
length previously [reached duplicate detection](strip-before.log.gz).
The revised reader [requires the schedule](strip-after.log.gz) on
block50 and on guest36 with bound management inputs. Older unbound
guest36 runs remain readable. A trusted controller and honest local
records are assumptions throughout.

## Acquisition

Use the [lab setup](../live-budget/#reproduce) in a clean tree at the
acquisition commit 23487a116c943ab953f1356ca8027fc8853eb448. Use a second tree with the updated offline
comparison for replay. The acquisition tree contains the schedule
change and its profile reader. Later reader changes do not affect
the runs. Use Bash and retain the same executable for both series.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RESERVED_EVENTS=1 AOS_FP_SOURCE_PERIOD=live-100
export AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
unset AOS_FENCE_FIRST AOS_LIVE_RECEIVER_TCG AOS_RESOURCE_INTERRUPT
cargo xtask fetch-guest --profile buildroot.toml
export AOS_LIVE_PERIOD=seven-net20-guest36-blk50
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
for profile in seven-net20-guest36 seven-net20-guest36-blk50
do
  AOS_LIVE_PERIOD="$profile" timeout -k 20 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
done
```

## Offline replay

The archives retain management and guest evidence, serial logs, provider
records, CPU observations, schedule sections and compiler extracts.
Outer administrative command lines are excluded. Absolute paths
identify the original runs. Extract to a path without spaces.

```sh
root=docs/qualification/dec26/receiver-block50
d=$(mktemp -d)
for mode in control candidate
do
  mkdir "$d/$mode"
  tar -xzf "$root/$mode/receipts.tar.gz" -C "$d/$mode"
done
p="$d/control/proof"
q="$d/candidate/proof"
export CONTROL_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest"
export CANDIDATE_PAIRS="$q/t1 $q/t1/guest $q/t2 $q/t2/guest $q/t3 $q/t3/guest"
FENCE_PAIRS="$CONTROL_PAIRS" make GUEST_OS=none qualification-check-live-fence
FENCE_PAIRS="$CANDIDATE_PAIRS" make GUEST_OS=none qualification-check-live-fence
make GUEST_OS=none qualification-compare-live-block50
```

The comparison requires six unique transfers, the same source,
probe, runner, resource inputs, CPU mask, guest schedule, QEMU
version and selected launch arguments. Each group must have one
consistent receiver digest, distinct from the other group. Both must
use default TCG and storage, network, storage withdrawal order.
The first JSON line gives signed candidate minus control intervals
in µs. The next two apply the independent series verdicts. A miss
in either group fails the comparison.

## Regression checks

The first prototype renamed the control and [broke two historical
replay tests](first.log.gz). Retaining both profiles fixed those
failures. The [acquisition code](https://github.com/jordanhubbard/agentos/commit/23487a116c943ab953f1356ca8027fc8853eb448)
passed [560 tests](component.log.gz) with 25 ignored, [host
checks](host.log.gz), [guest36 and policy checks](net36.log.gz)
and [make gate](gate.log.gz). The gate logged 27 AArch64, 10 x86_64
and 10 RISC-V QEMU passes including the two-guest VNET scenario.
It ran through the first two candidate trials and finished during
setup for the third. This is regression coverage on normal profiles.
The separate live runs exercise the opt-in profile.

The [offline changes](https://github.com/jordanhubbard/agentos/commit/60fa0283cd162c8278f9a32442733860f99df70f)
passed [561 tests](finalreader.log.gz) with 25 ignored,
[host checks](finalhost.log.gz), [four integration tests, historical
replay and repository policy](finalnet.log.gz). The previous TCG
comparison still [returned the same three JSON lines](tcg.log.gz)
and failed on timing. Supplying its archives to the new comparison
[failed on mixed accelerators](wrongmode.log.gz). These are host
reader changes. The full OS gate ran on the acquisition revision.

    cargo test --locked --offline -p xtask --lib --bin xtask
    make GUEST_OS=none qualification-check-live-net36 policy-check
    make test-host
    timeout -k 30 2000 taskset -c 16-27 make gate

Host and gate checks used REMOTEOS_SDL_BIN matching the
[recorded digest](../cm5-join/remoteos-sdl.digest).

## Results

**Keep the original 100 ms block period.** The [control](control/series.json)
passed all three trials. The [candidate](candidate/series.json) missed
the application deadline twice. Each receipt measures cut-loop entry
to application response, including retries. Total transfer includes
online migration work. Dispatch occurs before the response.

|Period ms|First withdrawal|Attempts|Dispatch ms|Application µs|Margin µs|Total transfer µs|
|---:|---|---:|---:|---:|---:|---:|
|100|Storage|4|3558|4477734|522266|22196183|
|100|Network|3|3647|4752120|247880|22330255|
|100|Storage|3|3357|4188670|811330|21890877|
|50|Storage|3|3456|4564249|435751|21724950|
|50|Network|6|3867|5034970|−34970|24010160|
|50|Storage|5|5464|6899747|−1899747|30097757|

|Pair|Change to wrong-volume refusal µs|Change to FP verification µs|Change after submission µs|Change to application µs|
|---|---:|---:|---:|---:|
|Storage 1|7401|−10020|188714|86515|
|Network|24220|9578|63334|282850|
|Storage 2|558374|130569|603633|2711077|

The [stage differences](comparison.json) use the two intervals ending
at wrong_volume_rejected and fp-verified. Both include controller
and VMM work. The two changes nearly cancel in pair one. In pair two
the candidate spent an extra 63334 µs after submission alone, exceeding
its 34970 µs miss. Pair three also had a 2.107 s longer cut to submission.
The candidate gave no consistent improvement. Different stop attempts,
host load and the earlier [control misses](../live-series-inputs/)
preclude a general timing guarantee or attributing the differences
to block replenishment alone.

Both series passed functional replay, retry coverage, storage and
network withdrawal, grant and refusal checks, disk, retained TCP and
clock checks. No clock sample moved backwards. The largest clock
and disk gaps respectively were 1.821 s and 4.408 s for the control,
1.622 s and 6.971 s for the candidate. Maximum final stop through
dispatch upper bounds were 2338302 and 3448417 µs. All guardians
reported scratch removed with zero remaining children.

Live and offline Make returned 0 for the control and 2 for the
candidate. Each [control](control/replay.log.gz) and
[candidate](candidate/replay.log.gz) offline JSON report matched
the acquisition JSON byte for byte. The [comparison](comparison.log.gz)
returned 2 and reproduced both independent reports after excluding
the added machine fields and sorting keys. Ordinary replay
[rejected a mixture](mixed.log.gz) of the first two controls and
last candidate. This evidence applies only to the single-host lab.
