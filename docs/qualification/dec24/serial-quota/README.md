# PL011 admission by caller identity

[Issue 508](https://github.com/jordanhubbard/agentos/issues/508) ·
[Criteria](../../acceptance.md#arm-uart-open-limits-and-control-capacity-508)

## Trust and capacity

Arm root identifies the log collector by its service role and writes
its full endpoint badge to the driver's existing read-only policy.
Badge zero belongs to the root task. The [driver](../../../../services/serial-mux/serial_pd.c)
counts open slots on each OPEN. All port numbers share a two-slot ceiling
per full badge. Duplicate capabilities with that badge share the ceiling.
Slot indices and client mappings stay the same. The first free index wins.

Reserve room for both root channels and the collector's first channel.
The collector's second open consumes ordinary capacity. With the collector
configured, five of eight slots remain for ordinary opens. Recompute
unfilled reservations from the same table on every request. A failed
request changes no counts. Closing a reserved handle restores its
reservation. All decisions execute in the single service loop.

|Condition|Reply|Payload|
|---|---|---|
|Two slots already held|SEL4_ERR_NO_MEM|SERIAL_ERR_QUOTA, zero|
|No unreserved space available to this caller|SEL4_ERR_NO_MEM|SERIAL_ERR_NO_SLOTS, zero|
|Admitted|SEL4_ERR_OK|SERIAL_OK, allocated slot|

The caller ceiling wins if both limits apply. Reservations grant no
input or baud rights. Root controls the badge namespace and must ship
with the corresponding driver. Multiple callers can exhaust ordinary
capacity. There is no time quota, automatic release on client death,
per-slot generation number or authenticated output origin. A stale
index remains dangerous if the same badge reopens it.

## Validation

Use the [Linux lab setup](../../runbook.md), SDK 0.8.0 and QEMU 10.2.1
TCG Arm virt. The [negative control](before.log) applies only the
contract, parent probe and xtask changes to the #507 tree. Its third
OPEN on another port failed the quota assertion. In the [new IRQ
run](test-serial-rx.log), the parent kept its normal log handle,
opened a second one and required quota denial on port 1. The slot
withstood the malformed CLOSE probes. The caller then closed the
handle, reopened the same index on port 1, closed again and continued
the normal diagnostic and fault checks.

The [host test](test-log-ring-host.log) fills five ordinary slots,
tries further opens around the three control opens in each possible
collector position, verifies exact replies and restores a released
collector reservation. A former owner cannot close a slot after a
different badge acquires it. The log bridge reserves through distinct
owners for the full-table case. The old standalone serial model does
not establish these guarantees.

    make test-log-ring-host
    make test-serial-rx QEMU_TEST_TIMEOUT=300
    make run-tests BOARD=qemu_virt_aarch64 QEMU_TEST_TIMEOUT=300
    make test-child-spawn test-child-late-write QEMU_TEST_TIMEOUT=300
    make test-log-rings test-log-isolation test-log-collector-fault QEMU_TEST_TIMEOUT=300
    make test-trace-paired QEMU_TEST_TIMEOUT=300
    make test-host
    cargo test --locked --offline -p xtask
    make gate QEMU_TEST_TIMEOUT=300

Both host commands and all focused targets exited zero. The Rust suite
reported 477 passed and 10 ignored. focused.gz, gate.gz and series-inputs.gz
contain identical Git object IDs for the 1,885 source and build inputs
checked in three private trees.

The [OS gate](gate.log.gz) passed all 47 board checks with the optional
RemoteOS SDL binary unavailable. Guest I/O, serial IRQs and two-guest
VNET reconciliation passed under the new admission limits.

## Standard pressure on the combined driver

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains
open. With no AOS overrides, run
`taskset -c 28-31 make qualification-trace-paired` on the lab host.
Thirty sequential boots shared the host with other QEMU jobs. Every
boot must meet both original limits for all three intervals, below 5%
rate loss and below 10% p99 increase. The medians here describe variation
across boots and cannot qualify a failing run.

|Interval|Median rate loss|Median p99 change|Rate misses|p99 misses|Both limits met|
|---|---:|---:|---:|---:|---:|
|Direct|4.38%|0.19%|12|11|12/30|
|64 calls|1.12%|0.86%|1|5|25/30|
|Combined|1.15%|1.25%|1|7|23/30|

All boots passed function, scheduling and [authority](series/authority.json).
Only **9/30** passed every cost check. In all 11 direct p99 misses at least
99.98% of the traced p99 sample elapsed through IPC return. That interval
includes scheduling and exceeded its control p99 counterpart by at least
292,685 ticks of the 62.5 MHz counter. Validation and publication on those
samples took at most 556 ticks. These measurements do not isolate the
effect of admission or receive work. The standard paired image does not
inject RX traffic or run the separate third OPEN probe.

[Live](live.log) and [offline replay](offline.log) exited 2 for cost.
To reproduce the latter from the checkout root, run the following.

```sh
set -eu
src=docs/qualification/dec24/serial-quota/series
work=$(mktemp -d)
for rc in "$src"/*.rc
do
    n=$(basename "$rc" .rc)
    cp "$rc" "$work/"
    gzip -dc "$src/$n.log.gz" >"$work/$n.log"
done
status=0
AOS_TRACE_REPLAY="$work" make qualification-trace-paired >"$work/run.log" 2>&1 || status=$?
test "$status" = 2
dir=$(sed -n 's/^Qualification evidence: //p' "$work/run.log")
cmp "$dir/timings.json" "$src/offline.json"
cmp "$dir/authority.json" "$src/authority.json"
sed 's/"replay": true/"replay": false/' "$dir/timings.json" | cmp - "$src/timings.json"
```
