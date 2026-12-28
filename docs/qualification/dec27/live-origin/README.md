# Reconciling live migration timestamps

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Replay](../../../../xtask/src/qualification/receiver_series/stages.rs)

At 4e75c9a7 changing the first retry event from 121144068 to
120600000 µs in the [dev archive](../live-release/dev/) left the
[report unchanged](before.log.gz). The event remained ordered but
preceded the end of its own storage drain. The [new check](after.log.gz)
rejects that transcript before producing JSON. Both commands return
Make status 2, so the exit code alone cannot distinguish these cases.

The [controller](../../../../xtask/src/qualification/handoff/checkpoint.rs)
records event times since run start and elapsed samples since cut-loop
entry. Both use its monotonic clock. Each observation bounds the offset
between origins. For example, the IRQ event follows suspension and
precedes resume. The retry follows drain completion and precedes the next
request. Require a common offset through dispatch, allowing one µs for
adding truncated durations. This covers held transfers with bound inputs
in live fence replay. Coordinated forgery remains possible with control of
the logs. No management or guest OS clock is compared to the controller.

## Offline replay on madmax

[Twenty series](matches.txt) each reproduced the archived JSON exactly.
Columns give Make status, input directory and output SHA-256. All passed
functional and retry checks. Five of sixty application receipts were
strictly under five seconds. No trio passed. These are existing single-host
QEMU trials across different profiles. No fresh transfer or OS change.

| Interval (µs) | Minimum | Median | Maximum |
|---|---:|---:|---:|
| Accepted IRQ event to dispatch event | 2338948 | 2752094.5 | 3525319 |
| Remaining time before submission | 987586 | 1528681.5 | 3220635 |
| Submission to receipt | 926326 | 1375222.5 | 2324983 |
| Cut entry to receipt | 4646744 | 5732154 | 7855386 |

Subtract source-irq from held_to_dispatch in dispatch_stages_us for the
first row. Subtract that interval from callback_budget_us.cut_to_submit
for the second, which includes both the initial hold and the final gap
between dispatch and submission. The last two rows use application_us
minus cut_to_submit and application_us respectively. Medians are per row.

Use the [offline command](../live-release/#reproduction) with each listed
directory as the archive source, extracting each into an empty directory.
For the negative case insert the following after setting p for dev.

    sed -i 's/"us":121144068/"us":120600000/' "$p/t1/guest/events.jsonl"

Expect inconsistent cut origin at fp-retry. Regression checks passed.

* [Rust tests](test.log.gz) with taskset -c 20-27 cargo test --locked --offline -p xtask
* [Host](host.log.gz) with taskset -c 20-27 make test-host
* [Policy](policy.log.gz) with make GUEST_OS=none policy-check
