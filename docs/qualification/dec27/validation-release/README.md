# Arbiter loss before validator retirement

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Trust boundary](../../../TCB.md#remote-resources-during-arm-migration) ·
[Recovery](../../runbook.md#disk-and-ownership-fault-matrix)

## Two records

A ready proposal in validation/2 previously satisfied the validation
condition in the management VMs while its issuer could still delete
and recreate it. The [earlier host check](../validator-retirement/)
revoked that credential before signaling the arbiter. It depended on
the host sending commands in order.

The [arbiter and destination](../../../../tools/management/owner.c) and
[both services](../../../../tools/management/custody.c) now also compare
release/2 in their own quorum transactions. Each needs a first-version
ready value for the same workload, epoch and port. Live service history
checks and the host closure snapshot include that condition too.

The [host](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
uses its existing revocation administrator to publish release/2 once.
It checks the validator cannot put or delete and verifies the original
decision. The publication transaction compares that modification revision
and value, both seals, intent, owner and prior start. A previous release,
successor start or either grant prevents publication. The validator,
arbiter, both controllers, both workers and both services lack write
access to release/2. No new credential is distributed.

## Fault

The source and destination are AArch64 QEMU boards with a 512 MiB
Buildroot workload. The single Linux host also runs seven management
VMs and separate guest and resource quorums. After both seals and a
real ready proposal, the harness sends a second challenge down the
existing arbiter SSH channel. The arbiter must attempt the ownership
transaction and report refusal. The harness kills and reaps the arbiter
VM before revoking the validator. The surviving administrator verifies
the proposal and commits quarantine. A conflicting publication of ready
must fail and return the original quarantine. The live services then
receive stale and successor requests while the guest remains paused.

This fault uses an explicit injection point. It does not test loss of
the Linux host, unexpected death detection, root compromise or physical
storage fencing. The host retains all credentials. Use a fresh quorum
and matching management images. An older management VM can omit the
release comparison.

## Reproduction

Use the [prerequisites](../../dec26/live-budget/#reproduce) and a host
with the same CPU topology. Begin without other AOS overrides. Stop
and inspect the logs if a fault test fails. Run each trial separately.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
export AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
cargo xtask fetch-guest --profile buildroot.toml
for first in storage network
do
  AOS_FENCE_FIRST="$first" AOS_RESOURCE_INTERRUPT=unretired \
    timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

For the [real key recreation test](real.log.gz), use a separate
three-voter cluster started and stopped by the test itself.

```sh
AOS_RESOURCE_FENCE=live taskset -c 16-27 cargo test -p xtask --locked --lib recreated_validation_is_not_the_original -- --ignored --nocapture
cargo test --locked --offline -p xtask
```

The archived event extracts omit command, launch and completed step
records and unused trailing whitespace. Use them with the targeted
[interruption checks](../../../../xtask/tests/live_fence.rs) and
[transfer checks](../../../../xtask/src/qualification/receiver_series/fence.rs).
The logs are trusted lab observations. They do not authenticate a
remote operator or prove the software stack correct.

## Interruption results

| First withdrawal | Ready proposal | Quarantine | Final storage and network sequence |
|---|---:|---:|---:|
| [Storage](storage/events.jsonl) | 10 | 11 | 511 |
| [Network](network/events.jsonl) | 10 | 11 | 470 |

The two revisions in each row refer to that run's independent etcd
cluster. Both arbiters reported partial refusal and then refusal after
the ready proposal. The host killed and reaped each arbiter before
testing the stale validator credential. The failed conflicting transactions
returned the original first-version quarantine record in both the
[storage](storage/release-replay.log) and [network](network/release-replay.log)
cases. The recorded owner remained Alpha. No Beta start or grant
existed. Both services kept their counters fixed across stale and new
requests. Both guest controllers reported remote release interrupted.
Neither observed dispatch or destination writer admission. The four
guardians removed scratch with no remaining children.

The [first replay attempt](fixtures-first.log.gz) incorrectly looked
for the later both-running event. The interrupted runs never reached
that stage. The [corrected checks](fixtures.log.gz) bind the proposal
to the earlier independent resource reservation and disk lock. They
also test missing events, a changed quarantine decision and injected
dispatch intent. All 14 integration tests passed. The first storage
trial predates the additional successful-transfer replay checks, so its
runner digest differs from the later trials. The management source
and tool manifests match. The runs are individual fault observations,
not a matched timing series.

## Healthy receiver

The [healthy guest](ordinary/guest/result.json) resumed with a matching
workload digest. The [service transcript](ordinary/events.jsonl) records
ready at revision 10 and a ready release at 11 before ownership, start
and both grants. Duplicate requests were refused. The destination and
remote volume digests matched after revocation. Both guardians reported
zero children remaining and removed scratch. The [outer test](ordinary/result.json)
failed on the five-second application limit and Make exited 2.

| [Measured interval](ordinary/transfer.json) | Seconds |
|---|---:|
| Application receipt | 5.706203 |
| Final stop through dispatch upper bound | 2.970113 |
| Total transfer | 26.919194 |
| Maximum sampled guest clock gap | 1.297960048 |

The guest clock had 18,229 samples and zero backward steps. These
overlapping intervals measure different effects. One successful guest
transfer cannot establish the cost of the extra quorum operation.

## Regression evidence

The [early host run](host.log.gz) failed because the new reader test
needed the ordinary record before that test had run. After acquiring it,
the [full Rust suite](all.log.gz) passed 666 tests with 61 ignored.
The [previous series](legacy-series.log.gz) reproduced its report
byte for byte with the original application deadline failure. Use the
[candidate archive and instructions](../live-source35/#reproduction).
See [versions](versions.txt) and the per-run inputs.sha256 files.

The [final host run](final-host.log.gz) used make test-host with
REMOTEOS_SDL_BIN set to the [pinned operator](../../dec26/cm5-join/remoteos-sdl.digest).
It passed, as did [make GUEST_OS=none policy-check](policy.log.gz)
and cargo fmt -p xtask -- --check. These changes affect the management
lab. The full OS gate was not rerun for this host protocol change.
