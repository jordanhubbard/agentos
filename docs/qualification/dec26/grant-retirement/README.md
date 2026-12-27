# Retire live grants after arbiter loss

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Original interruption](../quarantine/after/) ·
[Trust model](../../../TCB.md#remote-resources-during-arm-migration)

## Recovery boundary

The existing after fault leaves two consumed grants active even though
the guest has no release. The retire fault follows that same path through
both grants, then kills the arbiter before release. The independent
host supervisor still owns the guest gate and both management channels.
It requires a validated receiver and absence of the release indication.
It attempts both closures even if the first acknowledgement fails.

In the live resource lab, control step 5 is valid only for an active
second epoch. The [service](../../../../tools/management/custody.c)
serializes this request with traffic, closes admission, clears cached
publication and flushes the disk on the storage node. Each service
uses its own mTLS identity and existing key. It checks epoch-two
ownership and start, receiver approval for the same instance and port,
and the first version and value of its consumed grant. Its transaction
changes grant/storage/2 or grant/network/2 from the instance ID to
that ID followed by -retired. Regrant requires version zero. Neither
retirement clears the owner, start, validation or withdrawal records.

The [supervisor](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
checks repeated retirement, stale and current grant attempts, refused
traffic counters, stable sequence numbers and public EOF. It aborts
the waiting guest, checks the two authorities by linearizable reads,
and compares the remote guest region with the frozen source digest
after stopping the resource VMs.

## Operator response

Keep the destination paused and prevent further release. If either
service or the quorum is unavailable, treat that resource as possibly
active and isolate it independently. A refusal or missing response
cannot prove retirement. Preserve the per-instance records and frozen
bytes. Require matching terminal values for both keys and independent
service checks before declaring containment. Never delete a grant or
reuse either epoch to recover. Replacement needs separate authorization
and a verified new instance.

These are sequential closures in a controlled failure experiment.
The [partial-grant follow-up](../partial-grants/) also covers the
case where one service still has a pending request.
The test assumes responsive service VMs, a surviving host supervisor
and quorum, and exclusive control of the release path. It does not
supply autonomous failure detection, repair of a partial grant,
new workload placement, physical fencing or recovery after dispatch.

## Reproduce

Follow the [live setup](../quarantine/#reproduction). Supply the
four-board Microkit SDK, MGMT_DEPS, etcd and etcdctl 3.5.16, and the
[extracted NBD packages](../../volume.md#exercise-storage-side-revocation).
Use an isolated x86-64 Linux KVM host with private disposable files.
Clear other AOS overrides.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
    export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
    export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
    cargo xtask fetch-guest --profile buildroot.toml
    taskset -c 0-15 make qualification-live-retirement BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test live_fence

For a single order set AOS_RESOURCE_INTERRUPT=retire and
AOS_FENCE_FIRST=storage or network, then invoke qualification-live-fence
with the same affinity, a separate BUILD_TMP_DIR and a 1050 s timeout.
The outer resource test must pass. The inner transfer must fail for
remote release interruption, with cleanup verified at both layers.

## Failures retained

The [initial build](invalid/headers.log.gz) lacked nbdkit-plugin.h.
Loading the extracted nbdkit and libnbd headers and libraries resolved
it. The first storage attempt [failed the manifest check](invalid/result.json)
after the retirement target was added during the run. The [comparison](invalid/comparison.txt)
found only mk/qualification.mk had changed. Its results are excluded.
The rerun used the same guard and unchanged measured inputs.

The [first network attempt](handshake/outer.json) in a separate
private checkout on CPUs 16–31 stopped before withdrawal. It overlapped
other lab work on the same host. The [provider](handshake/provider-fp.log)
hit its three-second replica negotiation deadline. Linux reported
[failed I/O](handshake/console.txt) at sector 2048 but the shell
printed the ready line. The independent [disk check](handshake/result.json)
rejected the missing marker. Both guardians cleaned up. This does
not identify the cause of the delay or establish retirement. Keep
the timeout and disk check. The retry uses CPUs 0–15 after the
non-interrupted transfer ended.

## Control with no injected loss

The [storage-first control](control/result.json) **failed** the strict
five-second application gate. It used the same resource manifest and
normal live service path with AOS_RESOURCE_INTERRUPT unset.
[Guest checks](control/guest.json) passed and the [transfer report](control/transfer.json)
verified ownership replay and atomic disk readback. Dispatch occurred
at 4.687 s, the application replied at 6.617209 s and the transfer took
28.875765 s excluding setup. The final stop through dispatch upper
bound was 3.061109 s. Maximum observed gaps were 5.653 s for disk
records and 2.571 s for guest clock samples, with zero backward samples
among 21,200. These measure different intervals. This single trial
does not establish repeatable performance or isolate a regression.
See [issue 556](https://github.com/jordanhubbard/agentos/issues/556).
The evidence here contains selected events and reports. The independent
full timing series procedure remains in [the receiver study](../receiver-block50/).

## Retirement results

Both single-order invocations passed on the original CPU set with
the same [resource inputs](storage/inputs.sha256) and runner digest.
The [versions](versions.txt) start with the base commit. Each trial
used a separate instance, seven KVM management VMs, two Cortex-A57
QEMU virt boards, a 512 MiB Buildroot guest and two local etcd clusters.

| First withdrawal | Outer duration | Storage and network sequence before and after refusal probes | Blocked old guest writes | New guest I/O accepted |
| --- | ---: | ---: | ---: | ---: |
| [Storage](storage/events.jsonl) | 196.015 s | 457 | 10 | 0 |
| [Network](network/events.jsonl) | 208.033 s | 479 | 13 | 0 |

In both cases the arbiter died after two grants. Both services
reported retirement, refused repeated retirement and rejected
both epochs. Both refusal counters increased at each service.
The public TCP probe returned EOF. Owner and start still recorded
epoch two. Both consumed grant keys ended in -retired. No guest
release, writer or dispatch was observed. The remote volume
matched the frozen source after the guests stopped. The expected
[storage-first](storage/guest/result.json) and
[network-first](network/guest/result.json) guest interruptions
left no children or scratch.

[Offline replay](replay.log.gz) passed five tests. The retirement
test checks each manifest against the recorded preflight and final
hashes, both runner IDs within each trial, the barrier order,
terminal grants, counters, disk identity and cleanup. It rejects
ten altered records per trial, including a false dispatch. The
archive contains selected events and excludes command lines and
credentials. Local evidence is trusted and can be forged by root.

The [replica fault tests](replica2.log.gz) passed with
`make test-epoch-replica` and a private BUILD_TMP_DIR after setting
NBD_FILE_PLUGIN and NBD_DELAY_FILTER to the extracted absolute
[plugin paths](../replica-stall/). The [first invocation](replica.log.gz)
looked in the system plugin directory and failed. The late peer test
observed a 3001 ms refusal and gate release, followed by remote bytes
at 4011 ms. The unresolved marker still prevented reuse.

[Host tests](host.log.gz) passed with make test-host and the
[pinned client](../cm5-join/remoteos-sdl.digest). The final
[xtask run](all.log.gz) with cargo test --locked --offline -p xtask
passed 617 tests with 33 ignored. Cargo formatting and
[repository policy](policy.log.gz) passed. These are lab and host
changes. No new OS gate, hardware or formal verification result
is claimed.
