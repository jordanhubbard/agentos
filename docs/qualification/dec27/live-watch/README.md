# Resource inhibition after loss of SSH with carrier up

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Build inputs](versions.txt) ·
[Previous link-down trials](../../dec26/carrier-loss/) ·
[Trust boundary](../../../TCB.md)

## Protocol

The [live supervisor](../../../../xtask/src/qualification/quorum/remote/resources.rs)
opens a dedicated SSH session for each storage and network management
VM, using the existing host-key pin and client key. A local pipe
connects SSH stdout back to stdin. It carries no shell commands.
The [service helper](../../../../tools/management/custody.c) sends
one 16-byte random challenge and waits for an exact echo. Only then
does it send the probe start time to the VM's trusted local control
socket. The interval between successful rounds is at least 250 ms.

The service requires a first round before issuing grants. It checks
its own Linux CLOCK_BOOTTIME on subsequent renewals and on data
admission. A delayed echo cannot extend the start time. Stale,
nonincreasing and future timestamps cannot refresh authority. At a
gap of 2000 ms the next check latches denial for both data lanes,
clears publication and synchronizes storage. The carrier and down
counter checks remain active. The service retains its old epoch
for conditional retirement. A management outage can cause loss of
availability even when the underlying data path is healthy.

This is an additional local veto in the disposable management lab.
No remote participant may treat elapsed time as proof of retirement.
Trust includes the guest clock and kernel, local root helper, pinned
SSH client, supervisor and host. A privilege compromise can fake a
local pulse. A partition outside this SSH path may escape detection.
A stopped VM need not advance its clock. In-flight operations may
complete, and data may be admitted within the freshness interval.
Process replacement and durable recovery remain separate problems.

## End-to-end observations

Seven KVM management VMs and two Cortex-A57 QEMU boards shared one
Linux host. The guest workload used 512 MiB Buildroot and independent
storage and publication grants. After both grants and arbiter loss,
the [fault controller](../../../../xtask/src/qualification/quorum/remote/resources/live/closure.rs)
redirected traffic in both directions on the selected VM's admin
netdev to a null chardev. The data lanes remained connected. The
other resource retired independently. Each row below measures seconds
from the QMP response to the paired denial probes. The harness waits
for SSH failure first. These samples do not measure the expiry instant.

|Management path|First denial|Second denial|Quorum revisions|Final authority|
|---|---:|---:|---|---|
|[Restore storage](heal-storage/events.jsonl)|10.523|11.053|15 → 16|Both retired|
|[Restore network](heal-network/events.jsonl)|10.607|11.136|15 → 16|Both retired|
|[Storage unavailable](storage/events.jsonl)|10.641|21.410|15 → 15|Storage unresolved|
|[Network unavailable](network/events.jsonl)|10.605|21.275|15 → 15|Network unresolved|
|[Network link down and up](link-network/events.jsonl)|10.594|11.131|15 → 16|Both retired|

Beta used its enrolled identity to test queries, a last-sector write
and read, a frame and a fetch. The public client saw EOF. In both
restored packet trials the second denial preceded reconciliation.
The [storage](heal-storage/storage-watch-expired.log) and
[network](heal-network/network-watch-expired.log) helpers confirmed
watch expiry with unchanged carrier counters and recorded epoch two.
The persistent trials had no restored SSH channel for that local
observation. Both kept aggregate active state unknown and reported the
live grant. The workload remained quarantined. All five guest runs
intentionally failed at release. No destination writer or dispatch
was observed. This fault happens before guest release. It does not
exercise physical fencing or replacement of a corrupted guest.

## Reproduce

Use the [live setup](../../dec26/grant-retirement/#reproduce) and local
scratch. Start from a clean shell without other lab overrides. A
successful fault trial confirms the expected interruption.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
cargo xtask fetch-guest --profile buildroot.toml
for mode in partition isolate
do
  for first in storage network
  do
    AOS_MANAGEMENT_DROP=1 AOS_RESOURCE_INTERRUPT="$mode" AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
  done
done
AOS_RESOURCE_INTERRUPT=partition AOS_FENCE_FIRST=network timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

Only phase, action, transaction and principal events are retained.
Trailing spaces in diagnostics are stripped. Empty stdout files
document unsuccessful SSH calls. The echoed random bytes are not logged.

## Regression checks

The [ordinary guest](ordinary/guest/result.json) passed. The
[outer campaign](ordinary/result.json) failed on the
[application deadline](ordinary/transfer.json) after dispatch at
4030 ms and receipt at 5858886 µs. The stop through dispatch upper
bound was 2702513 µs. One sample cannot establish the watch cost.
[Issue 556](https://github.com/jordanhubbard/agentos/issues/556)
remains open. The six runner digests and all twelve management input
checks matched. All guest and outer guardians reported scratch cleanup
and zero remaining children.

* [Live fence tests](fixture.log.gz) passed 13 cases with
  `cargo test --locked --offline -p xtask --test live_fence`.
* [Full xtask](all.log.gz) passed 651 with 59 ignored using
  `cargo test --locked --offline -p xtask`.
* [Host](host.log.gz) passed with `make test-host` and the
  [pinned client](../../dec26/cm5-join/remoteos-sdl.digest).
* [Policy](policy.log.gz) passed via `make GUEST_OS=none policy-check`.
  Formatting passed via `cargo fmt -p xtask -- --check`.

The initial host compile rejected an ignored write result. The
service now checks the pulse acknowledgment. The initial QMP stdio
smoke attempt timed out. A private Unix QMP socket accepted filter
creation and deletion, and the four packet experiments used that
transport. No seL4 target change or new OS gate is claimed here.
