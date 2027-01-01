# Held migration timing bounds

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Replay inventory](replays.txt)

On [live-seed candidate](../live-seed/candidate/) trial one the accepted
IRQ was logged at 120667689 µs and stop-read at 120892265 µs. The
224576 µs interval contains the entire stop and standby hash. A single
edit to guest timing [failed the resource comparison](single.log.gz).
With matching edits to transfer.json the [parent](before.log.gz)
accepted 800001 µs of work in that interval as functional and rejected
only the application deadline. The [new replay](after.log.gz) rejects
the guest transcript itself, before resource comparison.

[Held replay](../../../../xtask/src/qualification/receiver_series/stages.rs)
bounds parallel stop, fence and final scan durations using accepted IRQ,
source reap and FP verification respectively. The stop worker also has
to contain held write verification through revocation. The controller
uses one monotonic clock. The transcript remains trusted. A party that
can rewrite all observations consistently could still forge timings.

## Results

All 22 three-transfer reports were byte-identical to the archived JSON.
Make exited 2 for the application deadline in every series. Only 5 of
66 receipts arrived within five seconds. [Arithmetic bounds](bounds.json)
leave 27 late even subtracting the entire joined duration of all three
reads, and 31 late separately subtracting the entire FIN to SYN interval.
These optimistic subtractions include required work and ignore interactions.
They are diagnostic, not measured speedups. The archives span different
configurations and are not independent performance samples. No new VM
or hardware timing measurement was made.

## Reproduction

Parent 6fd2c6cafd06334ccf60e59bed51a2175f79313d, rustc and Cargo 1.98.0.
Use the [live-seed setup](../live-seed/) and a fresh directory per replay.
For each directory in replays.txt run from repository root with d set
to the first column. Compare the JSON line to the corresponding series.json.

```sh
work=$(mktemp -d)
tar xzf "$d/receipts.tar.gz" -C "$work"
p="$work/proof"
FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
```

For the negative test use live-seed/candidate. In the extracted t1 guest
events.jsonl stop-read record replace stop_us 192291 with 800000 and
total_us 220159 with 800001 without reformatting the reserved file.
Repeat in t1/transfer.json and change overlap_min_us 192034 to 219901.
Run the same Make command after each edit.

For the aggregate set w to a temporary directory and copy replays.txt
there as replays. Run from the repository root.

```sh
jq -s '[.[].trials[]]|{trials:length,passed:map(select(.under_limit))|length,missing:map(select(.stop_times.total_us==null or .fence_times.total_us==null or .receiver_scan.total_us==null))|length,still_late:map(select(.application_us-.stop_times.total_us-.fence_times.total_us-.receiver_scan.total_us>=5000000))|length,late_even_without_fin_to_syn:map(select(.application_us-.callback_budget_us.fin_to_syn>=5000000))|length}' $(awk '{print $1"/series.json"}' "$w/replays")
```

* [Rust](rust.log.gz) via cargo test --locked --offline -p xtask
* [Host](host.log.gz) via make test-host
* [Policy](policy.log.gz) via make GUEST_OS=none policy-check
