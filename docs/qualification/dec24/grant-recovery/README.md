# Cold recovery after retiring a paused receiver grant

[Issue 501](https://github.com/jordanhubbard/agentos/issues/501) ·
[Criteria](../../acceptance.md#retiring-a-paused-receiver-grant-501) ·
[Previous refusal tests](../grant/README.md)

## Scope and trust

A single surviving Linux supervisor controls QMP, private networking,
disk files, NBD providers and three local etcd voters. This is a crash
test on Arm virt-10.2 Cortex-A57, Buildroot v7, QEMU 10.2.1 TCG,
64 MiB raw disk and seven-net20. It relies on the same trusted
supervisor holding the receiver paused until it reaps that process.
A PID is only a field in this run's issuance record. It would be unsafe
to infer termination from a PID lookup or to authorize a replacement
controller from this record alone.

[Import](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
keeps both writers stopped. Source exit precedes commit. Before dispatch,
the paused receiver has an idle isolated NIC and a published grant. After
killing and reaping it, the supervisor requires zero synced writes, rotates
the key and tests the old connection for denied write, flush, read and
reconnect. It stops the provider, rejects stale source rollback and
checks both full disks and the source journal. The old ungranted guard
must still reject takeover.

[Cold recovery](../../../../xtask/src/qualification/handoff/checkpoint.rs)
syncs a private copy and rechecks both originals. [Admission](../../../../xtask/src/qualification/quorum.rs)
uses the exact staged ownership, both source fences, PID and cut grant,
no dispatch intent, no retirement, no target fence and no prior recovery.
One transaction retains the grant, writes its retirement, fences the
target disk, advances ownership and records recovery. A replay must fail.
It is safe to use the frozen journal only because no activation or newer
writes are allowed. If any check fails, keep the writers stopped.
Do not clear the grant. An activated guest requires separate storage
reconciliation and fencing. There is no remote power, DMA or independent
host evidence. No guest RAM, session or TCP continuity survives this
recovery. Planned migration has separate acceptance.

## Receipts

* [First recovery](recover/result.json) took 31.345 s from the committed
  fault window through the fresh service proof. The whole scenario took
  141.237 s. The [journal](recover/cold-readback.console) has 11 contiguous
  sectors. [Guest output](recover/recovered.console) includes the durable
  write and three ping replies. Host checks compare all 64 MiB with the
  expected single change and require both originals unchanged.
* [Grant present](recover/txn-19.in), [old takeover refused](recover/txn-20.log),
  [wrong PID](recover/txn-22.in) and [wrong cut](recover/txn-23.in) probes,
  [atomic takeover](recover/txn-24.in), [duplicate denied](recover/txn-25.log)
  and [release](recover/txn-26.in) correspond to the [event log](recover/events.jsonl).
  PID and cut mismatches use read-only transactions. The duplicate submits
  the entire transaction again.
* [Disk corruption](grant-damage/result.json) stopped recovery before
  ownership changed. [Wrong scheduling profile](wrong-profile.log) failed
  option validation. Both are expected failures.
* The [post-intent check](recheck-loss/txn-20.in) uses the retirement
  guard after [activation intent](recheck-loss/txn-18.in). Its
  [failure](recheck-loss/txn-20.log) preserves target ownership and
  leaves zero running writers. The first loss run exercised only the older
  no-grant refusal. The additional read-only probe distinguishes the two.

## Reproduce

Use the [local live lab setup](../live-cold/README.md#reproduce) with
three etcd 3.5.16 voters, nbdkit, libnbd and the release SDK. Start in
a private local checkout with no other AOS overrides. Each command
creates a fresh instance. Use a 600 s outer timeout with a 15 s kill
grace. Run the failures separately.

```sh
export TMPDIR=/var/tmp AOS_LIVE_PERIOD=seven-net20
AOS_LIVE_FAULT=grant-cold make qualification-live-migration
AOS_LIVE_FAULT=grant-loss make qualification-live-migration
AOS_LIVE_FAULT=loss make qualification-live-migration
AOS_LIVE_FAULT=cold make qualification-live-migration
make qualification-live-migration
# Expect nonzero and corrupt recovery stage or changed origin
AOS_LIVE_FAULT=grant-damage make qualification-live-migration
# Expect nonzero and invalid live fault
AOS_LIVE_PERIOD=seven-refill AOS_LIVE_FAULT=grant-cold make qualification-live-migration
cargo test --offline --locked -p xtask --test live_migration
cargo test --offline --locked -p xtask
make test-host
make gate QEMU_TEST_TIMEOUT=300
```

Checkout-local scratch builds use their own Git base. [Initial source](source.gz),
[added intent probe](recheck-source.gz) and [long-path host check](verified-source.gz)
list Git object IDs and paths. Live runs used cores 0–11, repeated checks
8–11 and 28–31. Other QEMU jobs shared the host. Logs retain local paths.
Source lists cover source and build inputs. They do not identify a release.

## Regressions and evidence limits

* The [repeat recovery](recheck-grant-cold/result.json) read back
  12 sectors and took 32.151 s. [Repeated damage](recheck-grant-damage/result.json)
  again prevented takeover. Both successful recovery timings start at
  the committed fault window, before the grant and process loss, and
  end at the guest proof. They exclude later disk comparison and release.
* [Original grant loss](grant-loss/result.json) and [post-intent loss](loss/result.json)
  still left zero writers. [Pre-grant recovery](cold/result.json) passed
  in 29.941 s. The [ordinary migration](ordinary/result.json) measured
  a 2.428629–2.545852 s final stop and 3.543160 s application interval
  with 30 acknowledged records and no observed HTTP retry. This is one
  regression, not a timing series.
* All nine scenario receipts report zero children remaining and removal
  of scratch space. The [integration tests](../../../../xtask/tests/live_migration.rs)
  reconstruct the acknowledged sectors and compare the guest SHA-256
  and the exact transaction and denial receipts. The [final suite](final.log)
  includes both repetitions and the intent probe. It passed 477 tests,
  including all 15 live migration tests, with 10 ignored. The
  [host suite](final-host.log) also passed. [Final inputs](final-source.gz)
  differ from the combined gate checkout by the additional test cases.
* [Six Unix socket tests](long-path.log) exceeded SUN_LEN in the nested
  check checkout. The CC tests now bind and connect to the same private
  directory through a short relative path under Cargo, without changing
  the working directory. The [same-checkout rerun](xtask.log) passed.
  This change is confined to tests. It does not lift kernel path limits
  for arbitrary runtime socket arguments.

Each scenario directory keeps result.json and events.jsonl. The recovery
and refusal checks also keep the transactions and console receipts used
by the replay tests. Extract supporting.tar.gz in a private directory
for earlier quorum transactions, serial captures and supporting logs.

The [combined OS gate](gate.log.gz) exited zero with 46 board passes,
including both child fault modes and two-guest VNET reconciliation.
The optional RemoteOS SDL check skipped because its binary was absent.
The [packaged replay](packed-reader.log) passed all 15 migration tests
after collecting the supporting logs.
