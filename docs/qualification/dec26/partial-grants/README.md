# Cancel a delayed resource grant before guest dispatch

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Acceptance criteria](criteria.txt) · [Both grants consumed](../grant-retirement/) ·
[Trust model](../../../TCB.md#remote-resources-during-arm-migration)

## Failure and recovery

A grant to just one of the storage and publication services can outlive
the arbiter. Closing that service alone leaves the other service able
to grant access when its delayed instruction finally arrives. The
destination already has an owner, start record and approved receiver.
A stale client can therefore present a valid request.

The surviving supervisor keeps the release indication absent. It sends
the same closure command to each service over a separate administrative
connection. The service decides from local state and performs an etcd
compare and swap using its own identity. Neither service reads or
updates the other service's grant key.

| Local state | Expected grant key | Terminal value |
| --- | --- | --- |
| Active epoch two | First version with this instance ID | ID followed by -retired |
| Inactive | Absent | ID followed by -cancelled |
| Active epoch one or conflicting record | Any | Refuse |

Both paths check the current owner, start and receiver approval.
Cancellation also checks the approval version and both withdrawal
records. The [service loop](../../../../tools/management/custody.c)
orders grant requests and closure with local traffic. A grant first
makes the service active and requires retirement. A cancellation
first makes the key nonempty, so the grant's version-zero compare
fails. Duplicate closures cannot convert an existing record from one
terminal value to the other. The service closes locally before
publication. A failed transaction can leave its final status uncertain.

## Lab and operational limits

The [experiment](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
delays the second grant on the same SSH connection that completed
withdrawal. The first grant succeeds before the arbiter VM is killed.
After both closures and duplicate attempts, the supervisor sends the
held instruction. The original client must receive an explicit denial.
A disconnect, missing response or timeout fails the test.

Read both grant keys independently and verify the epoch, instance,
service state and refusal probes. A single terminal key cannot authorize
replacement. On uncertainty, withhold dispatch, isolate unreachable
resources, preserve the frozen bytes and reconcile both services before
fresh admission. Never delete a terminal key to retry. Only the test
supervisor selects this recovery path. Production failure detection,
replacing a failed service, post-dispatch faults, host loss and physical
fencing remain outside this experiment. The [exit observation trial](../arbiter-exit/)
checks the local arbiter process at the release boundary after both grants.

## Reproduction

Use the [same isolated host prerequisites](../grant-retirement/#reproduce),
including the pinned management dependencies, local etcd tools,
NBD packages, SDK and staged Buildroot inputs. Clear unrelated AOS
overrides. Do not change measured files between resource startup and exit.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
    export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
    export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
    cargo xtask fetch-guest --profile buildroot.toml
    taskset -c 0-15 make qualification-live-partial BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test live_fence

The paired target runs the following single-order command with first
set to storage and then network. The acquisition uses a separate
private tools directory for each invocation.

    AOS_RESOURCE_INTERRUPT=partial AOS_FENCE_FIRST="$first" \
      timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"

Require successful resource results and failed inner transfers with
the exact remote release interruption, no dispatch and full cleanup.
These fault scenarios do not measure successful migration downtime.

## Failure retained

The initial storage-only [attempt](conflict/result.json) stopped after
storage retirement. The network command tried to establish a second
set of reverse forwards while its original [pending command](conflict/live-network.log)
still owned the three loopback listeners. SSH [rejected the bind](conflict/network-retire.stderr).
The guardian reaped the remaining processes. This failed run provides
no evidence of network cancellation. [Original source digests](conflict/versions.txt)
and [corrected source digests](versions.txt) identify the change.

The supervisor now opens an independently authenticated command
connection without requesting additional forwards on the delayed
service. Its etcd client continues to use the existing loopback tunnel
and its own certificate. The other service receives a fresh tunnel.
The supervisor still checks both command results and requires the
delayed session itself to answer. No listener was exposed to the LAN.

## Results

Both live invocations used the same [input manifest](storage/inputs.sha256)
and runner hash, distinct instance IDs, two private etcd clusters,
seven KVM management VMs and two Cortex-A57 QEMU virt boards with
a 512 MiB Buildroot workload on one x86-64 Linux host. No physical
board or deployment disk was attached.

| Granted before loss | Retired | Cancelled | Delayed client | Storage / publication sequence during refusal probes | Outer duration |
| --- | --- | --- | --- | --- | --- |
| [Storage](storage/events.jsonl) | Storage | Network | [Refused](storage/live-network.log) | 460 / 460 | 198.928 s |
| [Network](network/events.jsonl) | Network | Storage | [Refused](network/live-storage.log) | 485 / 484 | 208.889 s |

The counters stayed fixed while old and new refusal counts increased.
Both runs blocked 12 stale guest writes each, accepted zero destination
guest operations, and returned EOF to the public probe. The owner and
start records preserved epoch two. Linearizable reads confirmed both
terminal grant values. The remote disk matched the frozen digest after
shutdown. Both [storage-first](storage/guest/result.json) and
[network-first](network/guest/result.json) guest transfers stopped at
the release barrier. No dispatch occurred. Both supervisors reported
complete cleanup.

[Six replay tests](replay.log.gz) passed. The partial test checks
both original service transcripts, matches runner and resource digests,
and rejects 13 changes per trial including a missing or successful late
grant, a substituted retirement value and a false dispatch. The archive
keeps selected events without credentials or command lines. It assumes
trusted local evidence. [Host regression](host.log.gz) passed using
make test-host with the [pinned client](../cm5-join/remoteos-sdl.digest).
The [full xtask run](all.log.gz) with cargo test --locked --offline
-p xtask passed 618 tests with 33 ignored. Formatting and
[policy checks](policy.log.gz) passed. No OS gate, healthy migration
timing, hardware acceptance or formal assurance is claimed by this run.
