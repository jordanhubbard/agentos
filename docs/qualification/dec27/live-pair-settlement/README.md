# One readiness record after guest replay

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Acceptance criteria](criteria.txt) · [Build inputs](versions.txt) ·
[Authority boundary](../../../TCB.md)

## Protocol

In the single-host QEMU management lab, the trusted controller requests
preparation only after functional guest replay. Each of the two services
checks local acceptance of epoch-two guest traffic and effective authority
on both sides of a linearizable transaction. The transaction checks the
owner, start, validation, local first grant and both live second grants.
Each service writes one instance, epoch and port tuple under its own
previously absent readiness key. The controller retries the write and
attempts settlement on both services before the second preparation.
All three attempts must fail. The harness also checks that peer grant
and readiness writes are denied by etcd.

Only a fresh check of both matching version-one tuples under the same
grant and authority conditions allows local settlement. This permits
an established owner to survive voter loss. Management echo and carrier
checks still apply. The trusted controller determines guest replay
success. The daemons cannot independently establish that fact.

[Service implementation](../../../../tools/management/custody.c) ·
[Fault harness](../../../../xtask/src/qualification/quorum/remote/resources/settlement.rs) ·
[Independent observer](../../../../tools/management/observe.c)

## Observations

Both fault runs completed guest dispatch and atomic readback. After
arbiter death a linearizable prefix read at revision 15 showed only
the first record. The harness killed both remaining voters. A pidfd
observer waited three seconds while the disposable supervisor was
stopped and saw EOF with no publication. On resume both daemons
reported expired quorum contact with fresh management echo, effective
epoch zero and refused late preparations and confirmations. Beta
queries, writes, reads, frames and fetches failed. Both refusal
counters advanced on both services. The journal seal, remote volume
digest and exclusive file and listener checks passed.

| First record | Next after voter loss, storage/network | Next on expiry and recheck | Application µs | Final stop upper bound µs |
|---|---|---|---:|---:|
| [Storage](settle-storage/settlement.json) · [events](settle-storage/events.jsonl) | 728/728 | 733/733 | 6418447 | 3192405 |
| [Network](settle-network/settlement.json) · [events](settle-network/events.jsonl) | 863/863 | 869/868 | 7316772 | 3306288 |

The first samples follow voter loss and precede the supervisor pause.
The two-second local detection window permits progress and in-flight
completion. The different final network and disk counters show why
the operator must retain quarantine. Neither grant was retired.
Restore quorum and independently verify grant history, both service
states, publication sequence and disk contents before any new admission.
No automatic recovery was exercised. Do not infer authority from silence.

The second readiness write and the two local confirmations are separate
operations. Loss between confirmations can still leave one service
settled. The test covers loss between preparations. The supervisor
resumes, and the evidence does not qualify permanent host loss, physical
fencing or independent failure domains. All application samples above
missed [the five-second objective](https://github.com/jordanhubbard/agentos/issues/556).

## Reproduction

Use [the lab dependencies](../../dec26/grant-retirement/#reproduce)
on an isolated Linux host with private scratch space. Begin without
other live overrides. The recorded trials reused cached guest inputs.
Populate them with `cargo xtask fetch-guest --profile buildroot.toml`
on a new host.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
for first in storage network
do
  AOS_RESOURCE_INTERRUPT=settle AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
AOS_RESOURCE_INTERRUPT=voter AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

The [earlier voter fault](voter-storage/events.jsonl) passed. Both
services refused early preparation and settlement before guest release.
The selected service rejected a delayed voter read. Both grants retired
and the guest remained withheld as intended.
The [inner result](voter-storage/guest/result.json) explicitly reports
the expected interrupted release.

The [first ordinary attempt](ordinary-first/guest/result.json) failed
before cut. Buildroot reached the console but all three pings to
10.0.2.2 went unanswered. The [serial capture](ordinary-first/guest/source.serial.gz)
records virtio TX. The underlying cause remains unknown. The
[unchanged rerun](ordinary/transfer.json) passed with dispatch at
3225 ms, application at 4519393 µs and final stop bounded above by
2327551 µs. After voter loss the [independent observer](ordinary/events.jsonl)
saw progress from 571 to 577 with the supervisor stopped.
One pass cannot establish sustained deadline compliance.

All five attempts used one runner digest and identical before and
after resource manifests. All ten guardians reported zero remaining
children and scratch removal. Event extracts retain phases, actions,
transactions and principals. Diagnostics omit trailing whitespace.
Management and inner guest instances have separate identifiers.

## Regression checks

The last two hashes in versions.txt cover the test module and its
registration added after the live trials. Run
`cargo test --locked --offline -p xtask --lib replay_paired_settlement`
to replay both quarantine records and the ordinary transcript. Negative
cases change counters, readiness replies, active epochs, publication
and raw readiness values. Historical transcripts remain readable.

* [cargo test --locked --offline -p xtask](all.log.gz) passed 657 with 59 ignored.
* [make GUEST_OS=none policy-check](policy.log.gz) passed.
* [make test-host](host.log.gz) passed.
* `cargo fmt -p xtask -- --check` passed.

These are management lab and host checks. No new kernel or physical
hardware qualification is claimed.
