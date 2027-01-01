# Management VM reset during interrupted release

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Acceptance criteria](criteria.txt) · [Build inputs](versions.txt)

The [daemon replacement test](../live-replace/) retained an identity
in /run. A management VM reset loses that file and its lock. In
[custody.c](../../../../tools/management/custody.c), creating a new
identity now requires a read-only etcd transaction over mTLS. Fresh
startup requires absent owner and absent grants for this role in
both epochs. Recovery requires the expected second owner, start,
validated port, first grant and live or retired second grant with
the corresponding version. The service requires the exact success
response and still takes an exclusive lock. Recovery always inhibits
client operations. A surviving grant can only be retired conditionally.

The [reset harness](../../../../xtask/src/qualification/quorum/remote/resources/live/closure/replacement/reboot.rs)
uses QMP system_reset after both grants and loss of one voter. The
peer retires between reset request and the SSH check for a new boot
ID. The original QEMU process retains its disk or public listener.
The harness checks the pinned SSH identity, empty custody paths and
device configuration, restores private interfaces, and tests fresh
and wrong-port refusals before inhibited retirement. A second reset
tests replay against already retired state.

This assumes a trusted QEMU host, intact provisioning and continuous
quorum history. No physical host power loss, device reassignment,
snapshot restore or automatic workload restart was exercised. Keep
the guest stopped on disagreement and follow the
[quarantine procedure](../../dec26/grant-retirement/#operator-response).

## Reproduction

Use [the lab dependencies](../../dec26/grant-retirement/#reproduce)
and private scratch space. Start without other live overrides. The
recorded runs reused cached guest inputs. Populate them on a new host
with `cargo xtask fetch-guest --profile buildroot.toml`.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
for first in storage network
do
  AOS_RESOURCE_INTERRUPT=reboot AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
AOS_RESOURCE_INTERRUPT=replace AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

## Observations

The [initial storage run](initial/result.json) failed because an SSH
forwarding diagnostic for the unavailable voter shared
[stderr](initial/storage-fresh.stderr) with the expected refusal.
OpenSSH now uses a separate diagnostic file via `-E`. The exact
service response check remains in place. Extracted events retain
phases, actions, transactions and principals. Selected diagnostics
omit trailing whitespace. Raw quorum snapshots are preserved.

| Resource | Reset to interface check with live grant | After retirement | Quorum revisions |
| --- | ---: | ---: | --- |
| [Storage](reboot-storage/events.jsonl) | 1.040175 s | 6.357388 s | 14 → 15 → 16 → 16 |
| [Network](reboot-network/events.jsonl) | 1.240689 s | 6.802620 s | 14 → 15 → 16 → 16 |

These single samples span the harness reset and reboot events,
including SSH and interface configuration. They do not measure guest
downtime. Each trial saw three distinct boot IDs in one QEMU process.
Only the peer retired at revision 15. Both grants were retired at 16
and replay left that revision unchanged. The interrupted inner
[storage](reboot-storage/guest/result.json) and
[network](reboot-network/guest/result.json) runs are intentional.
Neither dispatched a destination writer. In each case the final
guest volume digest matched the source fence.

The [process replacement control](replace-storage/result.json) passed.
The [first ordinary migration](ordinary-first/guest/result.json)
dispatched at 4235 ms. Its [receipt](ordinary-first/guest/events.jsonl)
at 5597 ms missed [issue 556](https://github.com/jordanhubbard/agentos/issues/556).
The timer progressed from 520 to 609. The subsequent probe did not
return the required probe-stopped marker. The [serial capture](ordinary-first/guest/target.serial.gz)
and SSH tail do not establish why. This trial did not reach final
integrity validation.

The [ordinary repeat](ordinary/guest/result.json) passed its inner
checks including atomic readback. The [outer gate](ordinary/result.json)
failed. [Dispatch](ordinary/transfer.json) took 5279 ms and the
application replied at 6373607 µs. The final stop upper bound through
dispatch was 3661689 µs. These samples cannot establish an overhead
delta. All five post-fix runs used the same runner digest, all ten
input checks matched, and all ten guardians reported scratch removal
and zero remaining children.

## Regression checks

The [replay test](../../../../xtask/src/qualification/quorum/remote/resources/live/closure/replacement/check.rs)
checks raw quorum snapshots, ordered events, boot identity continuity,
device counts, listener identity, rejected operations and the frozen
source digest. It also exercises altered evidence and injected dispatch
intent. Its [first run](unit-before.log.gz) expected storage-first
duplicate checks from the earlier daemon fixtures. The new reset
harness checks the rebooted resource first. The [corrected replay](unit.log.gz)
requires that order for resets and preserves the old fixture checks.
Run `cargo test --locked --offline -p xtask --lib replay_replacement`.

[xtask](all.log.gz) passed 652 tests with 59 ignored using
`cargo test --locked --offline -p xtask`. [Host tests](host.log.gz)
passed via `make test-host` with the
[pinned client](../../dec26/cm5-join/remoteos-sdl.digest).
[Policy](policy.log.gz) passed via `make GUEST_OS=none policy-check`.
`cargo fmt -p xtask -- --check` passed. This is management lab
evidence only. No new OS gate, physical test or proof is claimed.
