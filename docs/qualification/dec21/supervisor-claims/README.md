# Retaining activation across local supervisor death

[Scenario](../../supervisor.md#consumed-activation-slots) ·
[Acceptance](../../acceptance.md#supervisor-loss-with-a-consumed-activation-slot) ·
[Trust](../../../TCB.md#retaining-activation-after-board-supervisor-death)

One Linux host ran two or three AArch64 virt boards with the Buildroot
guest, a QEMU network switch and three private etcd voters per trial.
A separate trusted process retained custody. At supervisor death the
source and first prepared receiver had exited. One paused target and
the switch remained. Both were reaped. Independent processes tried to
release the reservation. The winning transaction left the activation
intact, deleted owner and any spare reservation and added both audits.
The three-slot cases killed the winner after that transaction. No case
granted permission to restart a writer.

|Final trial|Owner → activation → release revisions|Reap ms|Verified release ms|Cleanup reply|
|---|---|---:|---:|---|
|[Claimed, two](claimed2.json)|7 → 8 → 9|51|5765|Received|
|[Claimed, three](claimed3.json)|9 → 10 → 11|40|5750|Lost|
|[Retired, two](retired2.json)|7 → 8 → 9|50|5649|Received|
|[Retired, three](retired3.json)|9 → 10 → 11|60|6162|Lost|

Times start at supervisor kill. Release includes deliberately losing
quorum, refusal probes and readback. These are cleanup times. Application
outage continues because the receiver is gone. All four denied a live or
substituted process, reachable switch, conflicting lock, minority read,
stale owner, omitted activation, stale activation, wrong disposition and
replay. The three-slot cases also refused an altered spare revision.
The activation and cut observed by the worker matched the post-release
record. The clocks for worker and custodian events have separate origins.

Earlier [claimed](taken.json), [retired](empty.json) and
[ordinary committed](ordinary.json) runs passed before adding the
omitted-claim probe and second crash. Their run.delta substitutes one
file hash in tested.sha256. Versions lists the source parent and cached
NVMe checkout last. Overlays used prepared SDKs and guest images.
The host Rust checks passed 339 unit tests and six integration tests.
The ignored write test ran separately. See [host results](checks.txt).
This change exercises the host lab. No generic OS gate or hardware
qualification was performed for this increment.

```sh
proof=docs/qualification/dec21/supervisor-claims
sha256sum --strict -c "$proof/tested.sha256" "$proof/../planned-check/fixtures.sha256" "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
make test-host policy-check
make qualification-desktop-write
TMPDIR=/var/tmp timeout -k 15 405 make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=committed AOS_SUPERVISOR_SLOTS=2
```

Run the [four scenarios](../../supervisor.md#consumed-activation-slots)
in a prepared lab. The harness preserves raw events and serial logs in
each private evidence directory. Public excerpts retain phase decisions,
claim identity, kill and cleanup evidence and exclude command lines,
credentials and packet contents. Local command logs are under
_build/evidence/supervisor-claims-vmbIhv.
