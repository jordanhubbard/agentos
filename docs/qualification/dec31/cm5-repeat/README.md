# Two coordinator crashes during one six-board reservation

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Parent](base) · [Versions](versions) ·
[Recovery procedure](../../../../tools/cm5-pool/README.md#a-second-or-later-coordinator-loss)

The [issuer](../../../../xtask/src/cm5_reservation.rs) used to compare
the original allocation and fresh-job grants at every transfer. Those
conditions fail after the first transfer. The original request still
produces byte-identical transactions. For subsequent transfers the
issuer derives the current ID from every prior epoch, delivered CRL
digest and checkpoint digest in order. It checks the prior resume grants
and fence, every prior start at version one and all seven new starts
absent. A single authenticated etcd transaction replaces all holds and
grants. The issuer bounds the history at eight transfers. The tests
exercise two live transfers and up to eight in CLI generation.

## Execution

Three local etcd voters with TLS and role permissions, a Linux host
coordinator and six Linux QEMU workers per epoch. Slots 0, 2 and 4
used Arm virt TCG and the others x86 q35 KVM. Compute used software
Vulkan. The [live scenario](../../../../xtask/src/qualification/quorum/cm5/fleet_restart.rs)
uses the existing kill point after checkpoint save and before credit.
After each SIGKILL it reaps all six guests before transferring the job.

| Stage | Restored | New results | End |
|---|---|---|---|
| [Initial](final/initial/) | None | 12 CPU tiles saved | Coordinator killed |
| [First recovery](final/resume/) | 12 CPU | 12 CPU credited, 12 compute saved | Coordinator killed |
| [Second recovery](final/second-resume/) | 24 CPU, 12 compute | 12 compute credited | All six completions confirmed |

The [completed run](third.gz) observed 18 distinct worker boots. The
393904-byte transfer to tmpfs and 1181104-byte return to the original
filesystem each refused altered data, truncation, profile mismatch and
overwrite. All saved file hashes survived. The worker-local list stayed
at 17. The coordinator advanced to 18 during first recovery and reused
that independent floor for second recovery. [Stale fence](final/stale-source-fence.log),
[altered history](final/wrong-parent.log), [replayed transfer](final/second-replay.log)
and [obsolete release](final/obsolete-release.log) failed without
changing the key listing. Final retirement required another fence.
Twenty-one starts survived and no holds remained.

The [last coordinator](final/second-resume/coordinator.gz) verified both
196608-pixel maps with zero errors. The last twelve tiles were credited
1/3/1/3/1/3 with zero retries. The last crash observation to coordinator
exit was 21.187 seconds including refusal tests. Full test time was
61.26 seconds. The [single-transfer regression](single.gz) passed in
61.47 seconds on separate CPUs during the same run. These shared-host
observations measure job recovery. They establish no VM downtime bound,
physical fencing, distributed storage durability, VideoCore support,
native seL4 authority or DMA isolation. The test harness controls every
credential. The issuer trusts the checkpoint verification and the
operator's exclusion of old processes. No target OS code changed.

## Failures and checks

The [pilot](pilot.gz) omitted issuer and fencer provisioning for the
new test and stopped at the first permission check. The same selection
now controls provisioning and reservation. The [second run](second.gz)
saved both cuts but placed the second import alongside 116 other entries.
The importer test requires an otherwise empty destination parent. The
return path now uses a fresh directory with that check unchanged.

[Host tests](test-host.gz) passed including 712 focused tests with 193
ignored. The archived replay checks manifests, boot IDs, starts, map
reports and exact remaining dispatches. It rejects a changed CPU pending
count and replacement of one compute dispatch with an already saved tile.
It cannot independently prove process death or authentication.
[CLI tests](test-cm5-reserve.gz) matched the submitted second transfer,
inspection and retirement bytes and rejected malformed history and reused
epochs. Only the CLI fixture test was added after the live runs launched.

## Reproduction

Use the [mixed fleet prerequisites](../cm5-atomic/#reproduce) and
a private Linux lab on a different filesystem from /dev/shm. Keep KVM,
loopback and the recorded CPU sets available. Use fresh credentials and
directories. The lab contains private data. Keep it off shared storage.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
for mode in repeat confirm; do
    cpus=0-23
    if test "$mode" = confirm; then cpus=24-31; fi
    lab=$(mktemp -d)
    timeout -k 10 360 taskset -c "$cpus" make GUEST_OS=none \
        "qualification-cm5-fleet-restart-$mode" CM5_LAB="$lab"
done
make GUEST_OS=none test-cm5-reserve
taskset -c 0-15 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
```
