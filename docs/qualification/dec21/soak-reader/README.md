# Mixed workload replay

[Issue 460](https://github.com/jordanhubbard/agentos/issues/460) ·
[Acceptance](../../acceptance.md#replay-of-the-24-hour-mixed-workload-460) ·
[Reader](../../../../xtask/src/qualification/soak.rs)

Keep the entire local evidence directory including sibling handoff
directories. Also retain the [authenticated timing and serial records](../soak-boots/README.md)
under the corresponding _build/tmp. Point SOAK_RUN at the parent soak directory. Obtain the
expected Git revision independently. For the console run on madmax use

```sh
unit=agentos-qualification-soak-eoi-1221
base=$(systemctl --user show "$unit" -p WorkingDirectory --value)
test -n "$base" &&
  make qualification-check-soak \
    SOAK_RUN="$base/_build/evidence/soak-7qAVVg" \
    SOAK_REVISION=6ec80363878f3f0b6bce95bd99c9835635fd5d0d
```

Save the base path before a transient unit is collected. For a stopped
run substitute the retained checkout path. The JSON line reports
complete pairs, pending event count, the last completed timestamp and
per-cycle durations. Only exit zero with passed true qualifies replay.
A missing result gives terminal false. This alone cannot establish
process liveness. Inspect the actual service separately, including
exit status and remaining processes. Do not restart an active test.
A concurrent append can produce a short read. Recheck after completion.

The checker targets the 1200-second Ubuntu profile and QEMU 10.2.1.
It checks ordered make launches and returns, rejects unaccounted gaps
over one second between steps and compares monotonic intervals to
recorded durations with one second of tolerance. It checks the exact
native network marker and unique mixed logs, then compares the printed
handoff result to its sibling files, including scenario and guardian
cleanup. Each volatile Buildroot instance must retain its own HTTP
request and payload, ordered writes, process and clock witnesses, and
source retirement before target commit. These are local, trusted-host
records. A compromised producer can forge them. No physical fencing,
kernel proof, leak-free operation or per-guest migration follows.

## Observations during execution

The [older control](old.json) had 21 complete pairs with 127 volatile
writes and 4551897942 transferred bytes. Mixed runs took 734442–1099750 ms,
handoff steps took 52323–62341 ms and stop to running took 1649–1707 ms.
Its working tree differs from the required revision. The [new run](new.json)
was in mixed-0 at sampling. Both replay commands returned nonzero.
The [failed historical control](past.json) used a 900-second launch
and failed the command check immediately. See the [original failure](../soak-restart/README.md).
No 24-hour pass is recorded here.

For the [mutation trials](mutations.jsonl), copy the first nine parent
events and the first two mixed and move logs into private scratch with
their sibling handoff directories. The baseline must report two complete
pairs and exit nonzero. In the second handoff remove cleanup or fence,
or replace each listed console or HTTP record with the text changed,
restoring the copy between checks. Copy move-0 over move-1 to test ID
reuse, then mixed-0 over mixed-1 to test duplicate output. Rename mixed-1
to mixed-2 in the event stream to test a gap. All nine cases failed
at the expected check. No live evidence was altered.

[Source hashes](source.sha256) refer to the [tested overlay](checks.txt)
on the listed parent. Commands were cargo test --offline -p xtask,
make test-host policy-check and make qualification-desktop-write.
The SATA test ignored by the regular suite ran separately.
