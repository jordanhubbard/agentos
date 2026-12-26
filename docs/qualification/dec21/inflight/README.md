# Supervisor killed with a pending release proposal

[GitHub issue 437](https://github.com/jordanhubbard/agentos/issues/437) ·
[Acceptance](../../acceptance.md#release-transaction-interrupted-at-the-leader) ·
[Runbook](../../runbook.md#pending-release-at-supervisor-loss) ·
[Decision](../../decisions.md#observe-a-release-request-before-killing-the-supervisor)

The controller must read the reopened store. A pending RPC alone
does not predict whether the next leader will retain the entry.

| Run | Leader | Txns started / handled | Sample µs | Reopened decision | Scenario ms |
|---|---:|---:|---:|---|---:|
| [First](pending1.jsonl) | 0 | 17 / 16 | 16161 | Release already at revision 15 | 128426 |
| [Second](pending2.jsonl) | 0 | 17 / 16 | 13352 | No release. Published once at 16 | 127375 |
| [Third](pending3.jsonl) | 1 | 1 / 0 | 18806 | Release already at revision 15 | 129268 |
| [Portable runner](portable.jsonl) | 1 | 1 / 0 | 14452 | Release already at revision 15 | 108906 |

Separate local stores elected in term 2 and reopened in term 3.
Each leader reported one pending proposal. Sample time is host time
from submitting the input to observing the counters. The last column
includes setup, crash injection, cold guest replacement and cleanup.
Neither column measures a VM pause. Each guardian reported no remaining
children and removed scratch. Each observer reaped the transaction
client, two stopped followers, the leader and the PC board and gateway.
ARM exit and gateway revocation preceded submission. All 24 old-client
connection probes per run were denied. No shared-network fault or
physical host loss was injected.

In all three runs the controller verified the entire 64 MiB disk before
the cut and after quorum recovery, denied replay and confirmed the new
guest read the parent record. Each successor disk contained three
expected records. The [before](before-release.jsonl) and
[after](after-release.jsonl) controls passed. The [claim recreation](release-claim.jsonl)
and [pin change](release-pin.jsonl) tests returned the required failure,
confirmed the conflict and did not start a second guest.

## Reproduction

[Versions](versions.txt) lists the source parent and local NVMe base.
Use the [first overlay](first.sha256) on that base with the parent
repository configuration. Use parent versions of decisions.md and
results.md, the acceptance text from this change and the parent LAB.md.
The [kit overlay](kit.sha256) also includes the new LAB.md. All eight
local trees matched their input manifests. Use the pinned PC99 and
managed ARM virt media described in [the previous trial](../release-cut/README.md).
On Linux run the following and the installed commands in the runbook.

```sh
cargo test --offline -p xtask
make test-host policy-check qualification-desktop-write
make qualification-portable-kit
```

[Host checks](checks.txt) include the separately run SATA test. The
optional remoteos-sdl executable was absent. No target code changed.
No new OS gate, seL4 proof or physical acceptance is claimed.

[Run index](runs.txt) gives scenario, original directory, elapsed ms
and count of old-client denials. JSON files are guardian results.
JSONL excerpts preserve exact integer identities and append order
across independent clocks. The .in files show the transaction with
the final blank separator omitted. The six-process fence and decision
are scoped to a trusted local Linux observer, private files, an
otherwise idle quorum and the two emulated boards. The disk lab still
loses RAM state and live connections on this cold restart.

## Standalone repeat

The fourth run used a fresh extraction of the private Linux x86-64
archive at _build/evidence/portable-emCjsU/agentos-lab.tar.zst,
the pinned expanded desktop raw and the extracted managed profile.
Verify [archive digest](archive.sha256) and [contents](verify.txt).
The runner hash in both processes matches the packaged binary. These
are emulator inputs for a trusted local account, unsuitable for direct
installation on a Ryzen HP or Pi 5.

## Permission read regression

The [shared metrics reader](../../../../xtask/src/qualification/quorum/rpc.rs)
also measures Range calls on the storage worker path. Use the
[volume setup](../../volume.md) with fresh private storage and the
[retry procedure](../../volume.md#recovery-after-a-refused-first-launch).
Use the previous guardian's pin at each step. Retain generation two
and move only a separate disposable copy.

```sh
timeout -k 20 480 make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=restore AOS_SUPERVISOR_SLOTS=3 AOS_RESTORE_TAKEOVER=writing
timeout -k 20 360 make qualification-checkpoint-volume
timeout -k 20 360 make qualification-checkpoint-volume-move AOS_MOVE_RESUME=retry AOS_RELAY_FAULT=during
```

The [producer](producer.json) published a 23-record disk after
controller loss. A [separate process](restart.json) verified its pin
and published generation two. Its parent equals the producer's
manifest digest. Both guardians exited cleanly.

In checkpoint-volume-move-yDLwYf the [voter trace](range.jsonl)
recorded nine Range requests started and eight handled. The initial
worker failed admission with no board present. After both role
revocations the replacement finished the [cold transfer](range.json).
Source and destination record digests matched. Generation three names
generation two as parent and generation four names three. The lab
transferred 446209594 bytes in 746 ms and completed in 79882 ms.
Both sides reported zero remaining writers. The storage fence here
is a local directory lock. These timings do not measure remote storage.
