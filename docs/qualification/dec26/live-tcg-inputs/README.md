# Does a single-threaded receiver meet the live deadline?

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Default TCG control](../live-series-inputs/) ·
[Comparison reader](../../../../xtask/src/qualification/receiver_series/tcg.rs)

## Reproduce the experiment

Use the [control recipe](../live-series-inputs/#reproduction) on
591a79fa5ee6ec8e8153f67ebfda2d1219c1d63d for both runs. For the second
series only, set the following immediately before the timed Make command.

    export AOS_LIVE_RECEIVER_TCG=single

The lab ran seven KVM management VMs and two AArch64 virt-10.2 boards
on one x86_64 Linux host. Each board had one Cortex-A57 vCPU and 2 GiB
of RAM. The guest was a 512 MiB Buildroot VM. Both series used logical
CPUs 0–15. Host checks during parts of setup and cleanup used CPUs
16–25. Affinity does not ensure exclusive use. The control ran first.
Host load, cache state and retry counts can vary between trials.

## Replay offline

Use the current reader with Bash and the repository prerequisites.
The [archive](receipts.tar.gz) retains the same records as the control,
including guest serial logs and schedules. The outer management records
omit launch commands. Extract into distinct directories without spaces.

```sh
root=docs/qualification/dec26
d=$(mktemp -d)
mkdir "$d/control" "$d/candidate"
tar -xzf "$root/live-series-inputs/receipts.tar.gz" -C "$d/control"
tar -xzf "$root/live-tcg-inputs/receipts.tar.gz" -C "$d/candidate"
p="$d/control/proof"
q="$d/candidate/proof"
export CONTROL_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest"
export CANDIDATE_PAIRS="$q/t1 $q/t1/guest $q/t2 $q/t2/guest $q/t3 $q/t3/guest"
make GUEST_OS=none qualification-compare-live-tcg
```

Read [the comparison](comparison.log.gz) as three JSON lines followed
by the Make outcome. The first reports candidate minus control in
microseconds by JSON pointer. Negative values mean shorter intervals.
The next two apply the ordinary verdict independently to each group.
A deadline miss in either group fails the command. Keep the receiver
mode constant within ordinary qualification runs.

Compare only fresh identities and cuts in storage, network, storage
order. The reader checks the recorded management inputs, runner,
schedule, affinity, image and compiled probe digests, QEMU version
and selected machine arguments. The register package changes with
each instance. These consistency checks depend on trustworthy records.
They cannot attest the host or verify arbitrary QEMU command lines.

## Regression checks

In a disposable copy of the control, change the first hex digit of
the source image from a to 0 in t2/guest/events.jsonl. Use
`FENCE_PAIRS="$CONTROL_PAIRS" make GUEST_OS=none qualification-check-live-fence`.
[The previous reader](before.log.gz) still reported functional success
and failed only on timing. [The updated reader](after.log.gz) rejects
the mixed image identities. Reusing the control as the candidate
[failed](reuse.log.gz), as did [mixing receiver modes](mixed.log.gz)
in ordinary replay. The unchanged control report matched byte for byte.

[Host tests](host.log.gz) used REMOTEOS_SDL_BIN matching the
[pinned digest](../cm5-join/remoteos-sdl.digest).
[Cargo](rust.log.gz) passed 560 tests with 25 ignored.
[Four integration tests, the historical guest36 replay and policy
checks](net36.log.gz) passed. See [tool versions](versions.txt)
for acquisition and reader hashes in that order.

    make test-host
    cargo test --locked --offline -p xtask --lib --bin xtask
    make GUEST_OS=none qualification-check-live-net36 policy-check

Swapping the first two candidate pairs [failed on order](order.log.gz).
Adding a second memory argument changed the size of the reserved
events file and [failed on length](reservation.log.gz). Changing the
target's first 2G to 1G in the original t2 guest launch instead kept
the length intact and [failed on configuration](ram.log.gz).

## Results

**Keep default TCG. All six application receipts missed five seconds.**
The single-threaded receiver dispatched within five seconds on every
trial. That milestone precedes the application reply. The elapsed
time after submission increased for all three pairs.

|First withdrawal|Dispatch ms|After submission µs|Application µs|Application change µs|Transfer µs|
|---|---:|---:|---:|---:|---:|
|Storage|4185|1503136|5690497|−785458|27224999|
|Network|4388|1686010|6076021|+373984|29430328|
|Storage|4708|1833459|6543345|−266823|28004260|

[Pairwise differences](comparison.json) include cut to submission.
That interval decreased by 987887 and 509075 µs on storage trials
and increased by 232679 µs on the network trial. The number of stop
attempts changed from 3, 4, 5 to 2, 3, 5. One ordered series per mode
cannot isolate a causal effect.

Both groups passed retry coverage and functional replay including
storage and network withdrawals, duplicate refusal, disk checks,
clock and retained TCP data. For the [candidate](series.json), maximum
stop through dispatch upper bound was 3158377 µs. No clock sample
moved backwards. The largest clock gap was 1.725 s and largest disk
record gap 6.187 s. The [campaign](result.json) ran for 927.935 s.
Each inner and outer guardian removed scratch with zero children left.

The [original replay](acquired.log.gz), [offline replay](replay.log.gz)
and comparison all failed the application deadline (Make exit 2).
After excluding the added dispatch stages, offline JSON agreed with
all original fields. Excluding machine identity from each comparison
report reproduced both separate reports after sorting keys. No OS or
physical qualification is claimed.
