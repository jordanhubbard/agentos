# Selective notification masks (#492)

[Criteria](../../acceptance.md#selective-log-wakeup-diagnostic-492) ·
[Patch](badge.patch) · [Timed boots](pilots.jsonl) · [Host test](host.txt)

The original collector scans all registered rings at each wakeup.
On a disposable 0680deddd6 copy, the root task minted a per-client
mask in the existing write-only notification badge. The tag stays
at bit 63. A merged wake selects the union of bits. Clients 0 and
63, if present, share one scan bit. Attribution still comes from
the root-provided configuration and mapped ring. The startup scan
still covers all clients. Normal images remain unchanged.

The host checked all client pairs and scan slots. Three boots
completed 100 ordered pairs each within the original deadline.
All batch and combined comparisons passed. The direct publication
comparison passed on boot 2 only. Boot 1 measured 2780592 traced
p99 ticks against 119536 plain. Boot 3 lost 7.99% median direct
throughput. Other concurrent QEMU trials can affect the timings.
These results do not qualify the change or establish that the mask
caused the observed differences. Missing notifications, overlapping
producers and collector restart would require further testing.

Use the [paired environment](../trace-paired/README.md#procedures)
on a clean 0680deddd6 checkout with PROOF pointing to this archive.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/badge.patch"
make test-log-ring-host
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 20-23 make test-trace-paired QEMU_TEST_TIMEOUT=240
done
```
