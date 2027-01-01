# Matched host and guest builds across both withdrawal orders

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Report](series.json) · [Raw pair locations](pairs.jsonl) ·
[Campaign result](campaign.json) · [Checks](checks.txt)

**All three application deadlines failed.** Replay accepted the workload,
authority transitions and final storage denials for both withdrawal
orders. The stop through dispatch upper bound and transfer duration
met their respective limits on all three runs. The [extracted archive](receipts.tar.gz)
reproduced the report byte for byte and returned the same error.

One Linux host ran seven management VMs under KVM and two Cortex-A57
virt-10.2 boards under TCG. Each transfer used the same controller and
migration worker executable, source and receiver images, CPU mask,
guest36 compiled reservations and held source journal write. The
controllers, local storage and logs are trusted. The test concerns
a retained HTTP download and a separate callback. Physical-host
migration, power-loss safety and uninterrupted execution remain untested.

## Times in microseconds

|First withdrawal|First stop request|Accepted stop request|Stop through dispatch upper bound|Submit|Application|Total transfer|
|---|---:|---:|---:|---:|---:|---:|
|Storage|873152|1366152|3045847|4413584|6243958|30449496|
|Network|692427|1658021|2633978|4293758|5775995|26880341|
|Storage|743023|1298033|3135966|4434678|5958579|27641948|

Request, submit and application times start at cut-loop entry. The
upper bound starts at the accepted stop request. Transfer duration
includes the earlier online copy. The first request follows arming
and observing the held write. Acceptance took two, four and three
attempts. Dispatch markers were at 4411, 4291 and 4433 ms.

|Trial|Submission to FIN|FIN to SYN|SYN to callback|Miss by|Miss remaining if FIN to SYN were zero|
|---|---:|---:|---:|---:|---:|
|1|450222|1189329|190823|1243958|54629|
|2|711710|450477|320050|775995|325518|
|3|540673|714631|268597|958579|243948|

In each row even subtracting the entire interval between the two TCP
connections leaves a miss. Subtracting only the wait before the first
stop request also leaves a miss in every row. These are arithmetic
bounds holding other intervals constant. They do not predict a change
in application behavior. Focus further measurements on work before
dispatch as well as the response path. Do not move the start time
past the held write or remove the fencing probes.

No sampled clock moved backwards. Maximum clock sample gaps reached
2.298 s. Maximum intervals between observed disk records were 6.678,
5.582 and 6.341 s. Both providers recorded denied writes after
revocation. The campaign guardian reported no remaining children.

## Reproduce

Use [the lab setup](../live-host/) with the same CPU topology and
dependencies at 22cba6b3. Start without other AOS overrides.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
unset AOS_FENCE_FIRST
timeout -k 20 3400 taskset -c 0-15 make qualification-live-fence-series
```

The campaign ran for 999.487 seconds and exited 2. Use the evidence
revision for offline reproduction. The archive retains guest events,
serial output, provider transcripts and selected management records.
Management command lines are omitted. The original absolute paths
are identifiers only.

```sh
out=$(mktemp -d)
tar -xzf docs/qualification/dec26/live-matched/receipts.tar.gz -C "$out"
p="$out/proof"
FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" \
    make GUEST_OS=none qualification-check-live-fence
```

Expect exit 2 and "application deadline missed". This remains a failed
series even though the individual guest workers completed their workloads.
